// logscope: reads access logs (JSON lines), application logs (CSV) and a user table (SQLite),
// and prints one JSON report: routes with latency percentiles, hours, status codes, top users,
// plans and countries (a join with the user table), sessions, timeouts, failed logins and slow queries.
//
//	logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]
//
// DIR holds access.jsonl, app.csv and users.db (bench/flagship/gen.py makes them).
package main

import (
	"cmp"
	"database/sql"
	"encoding/csv"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"

	_ "github.com/mattn/go-sqlite3"
)

var (
	reID      = regexp.MustCompile(`/\d+`)
	reBot     = regexp.MustCompile(`(?i)bot|crawler|spider`)
	reTimeout = regexp.MustCompile(`timeout after (\d+)ms calling ([\w.-]+)`)
	reLogin   = regexp.MustCompile(`(?i)login failed for user (u\d+) from (\d{1,3}(?:\.\d{1,3}){3})`)
	reSlow    = regexp.MustCompile(`slow query \((\d+) ms\): (SELECT|UPDATE|INSERT|DELETE)`)
)

const (
	sessionGap = 1800
	chunks     = 64
)

type Options struct {
	Dir, Since, Until string
	Top, Routes       int
	Bots              bool
}

// Access is one line of access.jsonl; other keys of the line are skipped.
type Access struct {
	TS        string  `json:"ts"`
	Host      string  `json:"host"`
	Method    string  `json:"method"`
	Path      string  `json:"path"`
	Status    int32   `json:"status"`
	LatencyMS float64 `json:"latency_ms"`
	Bytes     int64   `json:"bytes"`
	User      string  `json:"user"`
	UA        string  `json:"ua"`
}

type RouteAcc struct {
	Requests, Errors, Bytes int64
	Lat                     []int32
}

type HourAcc struct{ Requests, Errors int64 }

type UserAcc struct {
	Requests, Errors, LatUS int64
	Times                   []int64
}

// AccessPart is what one chunk of access lines adds up to.
type AccessPart struct {
	Lines, Bad, Bots, Skipped int64
	Routes                    map[string]*RouteAcc
	Hours                     map[string]*HourAcc
	Status                    map[int32]int64
	Users                     map[string]*UserAcc
}

func newAccessPart() *AccessPart {
	return &AccessPart{Routes: map[string]*RouteAcc{}, Hours: map[string]*HourAcc{},
		Status: map[int32]int64{}, Users: map[string]*UserAcc{}}
}

type TimeoutAcc struct {
	Count, TotalMS int64
	MaxMS          int32
}

type LoginAcc struct {
	Count int64
	IPs   map[string]struct{}
}

type levelKey struct{ Service, Level string }

type AppPart struct {
	Lines, Bad int64
	Levels     map[levelKey]int64
	Timeouts   map[string]*TimeoutAcc
	Logins     map[string]*LoginAcc
	Slow       map[string][]int32
}

func newAppPart() *AppPart {
	return &AppPart{Levels: map[levelKey]int64{}, Timeouts: map[string]*TimeoutAcc{},
		Logins: map[string]*LoginAcc{}, Slow: map[string][]int32{}}
}

type UserInfo struct{ Plan, Country string }

type Summary struct {
	AccessLines    int64 `json:"access_lines"`
	BadAccessLines int64 `json:"bad_access_lines"`
	BotRequests    int64 `json:"bot_requests"`
	FilteredOut    int64 `json:"filtered_out"`
	Requests       int64 `json:"requests"`
	AppLines       int64 `json:"app_lines"`
	BadAppLines    int64 `json:"bad_app_lines"`
	UsersSeen      int64 `json:"users_seen"`
	UsersInDB      int64 `json:"users_in_db"`
}

type StatusOut struct {
	Status int32 `json:"status"`
	Count  int64 `json:"count"`
}

type RouteOut struct {
	Route    string `json:"route"`
	Requests int64  `json:"requests"`
	Errors   int64  `json:"errors"`
	ErrorBP  int64  `json:"error_bp"`
	P50US    int32  `json:"p50_us"`
	P90US    int32  `json:"p90_us"`
	P99US    int32  `json:"p99_us"`
	MaxUS    int32  `json:"max_us"`
	Bytes    int64  `json:"bytes"`
}

type HourOut struct {
	Hour     string `json:"hour"`
	Requests int64  `json:"requests"`
	Errors   int64  `json:"errors"`
}

type UserOut struct {
	User         string `json:"user"`
	Requests     int64  `json:"requests"`
	Errors       int64  `json:"errors"`
	AvgLatencyUS int64  `json:"avg_latency_us"`
	Plan         string `json:"plan"`
	Country      string `json:"country"`
}

type PlanOut struct {
	Plan         string `json:"plan"`
	Users        int64  `json:"users"`
	Requests     int64  `json:"requests"`
	Errors       int64  `json:"errors"`
	AvgLatencyUS int64  `json:"avg_latency_us"`
}

type CountryOut struct {
	Country  string `json:"country"`
	Users    int64  `json:"users"`
	Requests int64  `json:"requests"`
}

type SessionOut struct {
	Sessions                int64 `json:"sessions"`
	Users                   int64 `json:"users"`
	RequestsPerSessionX1000 int64 `json:"requests_per_session_x1000"`
	P50DurationS            int64 `json:"p50_duration_s"`
	P90DurationS            int64 `json:"p90_duration_s"`
	MaxDurationS            int64 `json:"max_duration_s"`
}

type TimeoutOut struct {
	Target string `json:"target"`
	Count  int64  `json:"count"`
	AvgMS  int64  `json:"avg_ms"`
	MaxMS  int32  `json:"max_ms"`
}

type LoginOut struct {
	User     string `json:"user"`
	Failures int64  `json:"failures"`
	IPs      int64  `json:"ips"`
}

type SlowOut struct {
	Kind  string `json:"kind"`
	Count int64  `json:"count"`
	P50MS int32  `json:"p50_ms"`
	P95MS int32  `json:"p95_ms"`
	MaxMS int32  `json:"max_ms"`
}

type LevelOut struct {
	Service string `json:"service"`
	Level   string `json:"level"`
	Count   int64  `json:"count"`
}

type Report struct {
	Summary      Summary      `json:"summary"`
	Status       []StatusOut  `json:"status"`
	Routes       []RouteOut   `json:"routes"`
	Hours        []HourOut    `json:"hours"`
	TopUsers     []UserOut    `json:"top_users"`
	Plans        []PlanOut    `json:"plans"`
	Countries    []CountryOut `json:"countries"`
	Sessions     SessionOut   `json:"sessions"`
	Timeouts     []TimeoutOut `json:"timeouts"`
	FailedLogins []LoginOut   `json:"failed_logins"`
	SlowQueries  []SlowOut    `json:"slow_queries"`
	Levels       []LevelOut   `json:"levels"`
}

const usage = `usage: logscope DIR [--since TS] [--until TS] [--top N] [--routes N] [--bots]

  DIR        folder with access.jsonl, app.csv and users.db
  --since    only requests at or after this time prefix, e.g. 2026-03-14T06
  --until    only requests before this time prefix
  --top      rows in the top lists (10)
  --routes   rows in the route list (15)
  --bots     keep requests of crawlers`

func parseOptions(words []string) (Options, error) {
	o := Options{Top: 10, Routes: 15}
	for i := 0; i < len(words); i++ {
		w := words[i]
		value := func() (string, error) {
			if i+1 >= len(words) {
				return "", fmt.Errorf("%s needs a value", w)
			}
			i++
			return words[i], nil
		}
		var err error
		switch {
		case w == "-h" || w == "--help":
			fmt.Println(usage)
			os.Exit(0)
		case w == "--since":
			o.Since, err = value()
		case w == "--until":
			o.Until, err = value()
		case w == "--top" || w == "--routes":
			var v string
			if v, err = value(); err == nil {
				n, e := strconv.Atoi(v)
				if e != nil || n < 0 {
					return o, fmt.Errorf("%s takes a number", w)
				}
				if w == "--top" {
					o.Top = n
				} else {
					o.Routes = n
				}
			}
		case w == "--bots":
			o.Bots = true
		case strings.HasPrefix(w, "-"):
			return o, fmt.Errorf("unknown option %s\n%s", w, usage)
		case o.Dir == "":
			o.Dir = w
		default:
			return o, fmt.Errorf("unexpected argument %s\n%s", w, usage)
		}
		if err != nil {
			return o, err
		}
	}
	if o.Dir == "" {
		return o, errors.New(usage)
	}
	return o, nil
}

func floorDiv(a, b int64) int64 {
	q := a / b
	if (a%b != 0) && ((a < 0) != (b < 0)) {
		q--
	}
	return q
}

// parseTS gives the seconds since 1970 of a time like 2026-03-14T12:34:56Z (days from civil, H. Hinnant).
func parseTS(ts string) (int64, error) {
	if len(ts) < 19 || ts[4] != '-' || ts[10] != 'T' {
		return 0, fmt.Errorf("bad time: %s", ts)
	}
	var err error
	num := func(a, z int) int64 {
		n, e := strconv.ParseInt(ts[a:z], 10, 64)
		if e != nil {
			err = e
		}
		return n
	}
	y, m, d := num(0, 4), num(5, 7), num(8, 10)
	if m <= 2 {
		y--
	}
	era := floorDiv(y, 400)
	yoe := y - era*400
	mp := m + 9
	if m > 2 {
		mp = m - 3
	}
	doy := (153*mp+2)/5 + d - 1
	doe := yoe*365 + yoe/4 - yoe/100 + doy
	days := era*146097 + doe - 719468
	secs := days*86400 + num(11, 13)*3600 + num(14, 16)*60 + num(17, 19)
	return secs, err
}

// routeOf turns "GET /api/v1/users/42?x=1" into "GET /api/v1/users/:id".
func routeOf(method, path string) string {
	base, _, _ := strings.Cut(path, "?")
	return method + " " + reID.ReplaceAllLiteralString(base, "/:id")
}

// pct is the nearest rank on a sorted slice.
func pct[T any](sorted []T, p int) T {
	var zero T
	if len(sorted) == 0 {
		return zero
	}
	return sorted[(len(sorted)-1)*p/100]
}

func inRange(ts string, o *Options) bool {
	return !(o.Since != "" && ts < o.Since || o.Until != "" && ts >= o.Until)
}

func (p *AccessPart) add(a *Access, secs int64) {
	err := a.Status >= 500
	us := int32(a.LatencyMS*1000.0 + 0.5)
	key := routeOf(a.Method, a.Path)
	r := p.Routes[key]
	if r == nil {
		r = &RouteAcc{}
		p.Routes[key] = r
	}
	r.Requests++
	r.Bytes += a.Bytes
	r.Lat = append(r.Lat, us)
	h := p.Hours[a.TS[:13]]
	if h == nil {
		h = &HourAcc{}
		p.Hours[a.TS[:13]] = h
	}
	h.Requests++
	p.Status[a.Status]++
	if a.User != "-" {
		u := p.Users[a.User]
		if u == nil {
			u = &UserAcc{}
			p.Users[a.User] = u
		}
		u.Requests++
		u.LatUS += int64(us)
		u.Times = append(u.Times, secs)
		if err {
			u.Errors++
		}
	}
	if err {
		r.Errors++
		h.Errors++
	}
}

func (p *AccessPart) merge(q *AccessPart) {
	p.Lines += q.Lines
	p.Bad += q.Bad
	p.Bots += q.Bots
	p.Skipped += q.Skipped
	for k, r := range q.Routes {
		if t := p.Routes[k]; t == nil {
			p.Routes[k] = r
		} else {
			t.Requests += r.Requests
			t.Errors += r.Errors
			t.Bytes += r.Bytes
			t.Lat = append(t.Lat, r.Lat...)
		}
	}
	for k, h := range q.Hours {
		if t := p.Hours[k]; t == nil {
			p.Hours[k] = h
		} else {
			t.Requests += h.Requests
			t.Errors += h.Errors
		}
	}
	for k, n := range q.Status {
		p.Status[k] += n
	}
	for k, u := range q.Users {
		if t := p.Users[k]; t == nil {
			p.Users[k] = u
		} else {
			t.Requests += u.Requests
			t.Errors += u.Errors
			t.LatUS += u.LatUS
			t.Times = append(t.Times, u.Times...)
		}
	}
}

// scanAccess adds up some lines of access.jsonl.
func scanAccess(lines []string, o *Options) *AccessPart {
	part := newAccessPart()
	for _, line := range lines {
		if line == "" {
			continue
		}
		part.Lines++
		var a Access
		if json.Unmarshal([]byte(line), &a) != nil {
			part.Bad++
			continue
		}
		if !inRange(a.TS, o) {
			part.Skipped++
			continue
		}
		if !o.Bots && reBot.MatchString(a.UA) {
			part.Bots++
			continue
		}
		if secs, err := parseTS(a.TS); err == nil {
			part.add(&a, secs)
		} else {
			part.Bad++
		}
	}
	return part
}

// inChunks runs f on CHUNKS parts of n items at the same time and returns the results in order.
func inChunks[T any](n int, f func(lo, hi int) T) []T {
	size := max((n+chunks-1)/chunks, 1)
	var out []T
	var wg sync.WaitGroup
	for lo := 0; lo < n; lo += size {
		out = append(out, *new(T))
	}
	for i, lo := 0, 0; lo < n; i, lo = i+1, lo+size {
		wg.Add(1)
		go func(i, lo int) {
			defer wg.Done()
			out[i] = f(lo, min(lo+size, n))
		}(i, lo)
	}
	wg.Wait()
	return out
}

func readAccess(o *Options) (*AccessPart, error) {
	path := o.Dir + "/access.jsonl"
	text, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	lines := strings.Split(string(text), "\n")
	parts := inChunks(len(lines), func(lo, hi int) *AccessPart { return scanAccess(lines[lo:hi], o) })
	all := newAccessPart()
	for _, p := range parts {
		all.merge(p)
	}
	return all, nil
}

func (p *AppPart) merge(q *AppPart) {
	p.Lines += q.Lines
	p.Bad += q.Bad
	for k, n := range q.Levels {
		p.Levels[k] += n
	}
	for k, t := range q.Timeouts {
		if a := p.Timeouts[k]; a == nil {
			p.Timeouts[k] = t
		} else {
			a.Count += t.Count
			a.TotalMS += t.TotalMS
			a.MaxMS = max(a.MaxMS, t.MaxMS)
		}
	}
	for k, l := range q.Logins {
		if a := p.Logins[k]; a == nil {
			p.Logins[k] = l
		} else {
			a.Count += l.Count
			for ip := range l.IPs {
				a.IPs[ip] = struct{}{}
			}
		}
	}
	for k, v := range q.Slow {
		p.Slow[k] = append(p.Slow[k], v...)
	}
}

func atoi32(s string) int32 {
	n, err := strconv.ParseInt(s, 10, 32)
	if err != nil {
		return 0
	}
	return int32(n)
}

// scanApp adds up some rows of app.csv: ts, host, service, level, message.
func scanApp(rows [][]string, o *Options) *AppPart {
	part := newAppPart()
	for _, row := range rows {
		part.Lines++
		if len(row) != 5 {
			part.Bad++
			continue
		}
		if !inRange(row[0], o) {
			continue
		}
		part.Levels[levelKey{row[2], row[3]}]++
		msg := row[4]
		if strings.HasPrefix(msg, "timeout") {
			if c := reTimeout.FindStringSubmatch(msg); c != nil {
				ms := atoi32(c[1])
				t := part.Timeouts[c[2]]
				if t == nil {
					t = &TimeoutAcc{}
					part.Timeouts[c[2]] = t
				}
				t.Count++
				t.TotalMS += int64(ms)
				t.MaxMS = max(t.MaxMS, ms)
			}
		} else if strings.HasPrefix(msg, "slow") {
			if c := reSlow.FindStringSubmatch(msg); c != nil {
				part.Slow[c[2]] = append(part.Slow[c[2]], atoi32(c[1]))
			}
		} else if c := reLogin.FindStringSubmatch(msg); c != nil {
			l := part.Logins[c[1]]
			if l == nil {
				l = &LoginAcc{IPs: map[string]struct{}{}}
				part.Logins[c[1]] = l
			}
			l.Count++
			l.IPs[c[2]] = struct{}{}
		}
	}
	return part
}

func readApp(o *Options) (*AppPart, error) {
	f, err := os.Open(o.Dir + "/app.csv")
	if err != nil {
		return nil, err
	}
	defer f.Close()
	rd := csv.NewReader(f)
	rd.FieldsPerRecord = -1
	rd.ReuseRecord = false
	if _, err := rd.Read(); err != nil && err != io.EOF { // the header
		return nil, err
	}
	rows, err := rd.ReadAll()
	if err != nil {
		return nil, err
	}
	parts := inChunks(len(rows), func(lo, hi int) *AppPart { return scanApp(rows[lo:hi], o) })
	all := newAppPart()
	for _, p := range parts {
		all.merge(p)
	}
	return all, nil
}

func readUsers(path string) (map[string]UserInfo, error) {
	db, err := sql.Open("sqlite3", "file:"+path+"?mode=ro")
	if err != nil {
		return nil, err
	}
	defer db.Close()
	rows, err := db.Query("select id, plan, country from users")
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	users := map[string]UserInfo{}
	for rows.Next() {
		var id string
		var u UserInfo
		if err := rows.Scan(&id, &u.Plan, &u.Country); err != nil {
			return nil, err
		}
		users[id] = u
	}
	return users, rows.Err()
}

func routeRows(a *AccessPart, limit int) []RouteOut {
	names := make([]string, 0, len(a.Routes))
	for k := range a.Routes {
		names = append(names, k)
	}
	out := inChunks(len(names), func(lo, hi int) []RouteOut {
		var rs []RouteOut
		for _, name := range names[lo:hi] {
			r := a.Routes[name]
			lat := slices.Clone(r.Lat)
			slices.Sort(lat)
			rs = append(rs, RouteOut{Route: name, Requests: r.Requests, Errors: r.Errors,
				ErrorBP: r.Errors * 10000 / r.Requests, P50US: pct(lat, 50), P90US: pct(lat, 90),
				P99US: pct(lat, 99), MaxUS: pct(lat, 100), Bytes: r.Bytes})
		}
		return rs
	})
	rows := append([]RouteOut{}, slices.Concat(out...)...)
	slices.SortFunc(rows, func(x, y RouteOut) int {
		return cmp.Or(cmp.Compare(y.Requests, x.Requests), strings.Compare(x.Route, y.Route))
	})
	return rows[:min(limit, len(rows))]
}

func hourRows(a *AccessPart) []HourOut {
	out := []HourOut{}
	for h, v := range a.Hours {
		out = append(out, HourOut{h, v.Requests, v.Errors})
	}
	slices.SortFunc(out, func(x, y HourOut) int { return strings.Compare(x.Hour, y.Hour) })
	return out
}

func statusRows(a *AccessPart) []StatusOut {
	out := []StatusOut{}
	for s, n := range a.Status {
		out = append(out, StatusOut{s, n})
	}
	slices.SortFunc(out, func(x, y StatusOut) int { return cmp.Compare(x.Status, y.Status) })
	return out
}

func infoOf(users map[string]UserInfo, id string) UserInfo {
	if u, ok := users[id]; ok {
		return u
	}
	return UserInfo{"unknown", "unknown"}
}

func userRows(a *AccessPart, users map[string]UserInfo, limit int) []UserOut {
	ids := make([]string, 0, len(a.Users))
	for id := range a.Users {
		ids = append(ids, id)
	}
	slices.SortFunc(ids, func(x, y string) int {
		return cmp.Or(cmp.Compare(a.Users[y].Requests, a.Users[x].Requests), strings.Compare(x, y))
	})
	out := []UserOut{}
	for _, id := range ids[:min(limit, len(ids))] {
		u, info := a.Users[id], infoOf(users, id)
		out = append(out, UserOut{id, u.Requests, u.Errors, u.LatUS / u.Requests, info.Plan, info.Country})
	}
	return out
}

func planRows(a *AccessPart, users map[string]UserInfo) []PlanOut {
	plans := map[string]*PlanOut{}
	lat := map[string]int64{}
	for id, u := range a.Users {
		plan := infoOf(users, id).Plan
		p := plans[plan]
		if p == nil {
			p = &PlanOut{Plan: plan}
			plans[plan] = p
		}
		p.Users++
		p.Requests += u.Requests
		p.Errors += u.Errors
		lat[plan] += u.LatUS
	}
	out := []PlanOut{}
	for name, p := range plans {
		p.AvgLatencyUS = lat[name] / p.Requests
		out = append(out, *p)
	}
	slices.SortFunc(out, func(x, y PlanOut) int { return strings.Compare(x.Plan, y.Plan) })
	return out
}

func countryRows(a *AccessPart, users map[string]UserInfo, limit int) []CountryOut {
	by := map[string]*CountryOut{}
	for id, u := range a.Users {
		c := infoOf(users, id).Country
		e := by[c]
		if e == nil {
			e = &CountryOut{Country: c}
			by[c] = e
		}
		e.Users++
		e.Requests += u.Requests
	}
	out := []CountryOut{}
	for _, e := range by {
		out = append(out, *e)
	}
	slices.SortFunc(out, func(x, y CountryOut) int {
		return cmp.Or(cmp.Compare(y.Requests, x.Requests), strings.Compare(x.Country, y.Country))
	})
	return out[:min(limit, len(out))]
}

// sessionRows: a session ends after sessionGap seconds without a request.
func sessionRows(a *AccessPart) SessionOut {
	us := make([]*UserAcc, 0, len(a.Users))
	var requests int64
	for _, u := range a.Users {
		us = append(us, u)
		requests += u.Requests
	}
	parts := inChunks(len(us), func(lo, hi int) []int64 {
		var durs []int64
		for _, u := range us[lo:hi] {
			t := slices.Clone(u.Times)
			slices.Sort(t)
			start := t[0]
			for i := 1; i < len(t); i++ {
				if t[i]-t[i-1] > sessionGap {
					durs = append(durs, t[i-1]-start)
					start = t[i]
				}
			}
			durs = append(durs, t[len(t)-1]-start)
		}
		return durs
	})
	all := slices.Concat(parts...)
	slices.Sort(all)
	n := int64(len(all))
	return SessionOut{Sessions: n, Users: int64(len(a.Users)), RequestsPerSessionX1000: requests * 1000 / max(n, 1),
		P50DurationS: pct(all, 50), P90DurationS: pct(all, 90), MaxDurationS: pct(all, 100)}
}

func timeoutRows(p *AppPart) []TimeoutOut {
	out := []TimeoutOut{}
	for k, t := range p.Timeouts {
		out = append(out, TimeoutOut{k, t.Count, t.TotalMS / t.Count, t.MaxMS})
	}
	slices.SortFunc(out, func(x, y TimeoutOut) int {
		return cmp.Or(cmp.Compare(y.Count, x.Count), strings.Compare(x.Target, y.Target))
	})
	return out
}

func loginRows(p *AppPart, limit int) []LoginOut {
	out := []LoginOut{}
	for k, l := range p.Logins {
		out = append(out, LoginOut{k, l.Count, int64(len(l.IPs))})
	}
	slices.SortFunc(out, func(x, y LoginOut) int {
		return cmp.Or(cmp.Compare(y.Failures, x.Failures), strings.Compare(x.User, y.User))
	})
	return out[:min(limit, len(out))]
}

func slowRows(p *AppPart) []SlowOut {
	out := []SlowOut{}
	for k, v := range p.Slow {
		ms := slices.Clone(v)
		slices.Sort(ms)
		out = append(out, SlowOut{k, int64(len(ms)), pct(ms, 50), pct(ms, 95), pct(ms, 100)})
	}
	slices.SortFunc(out, func(x, y SlowOut) int { return strings.Compare(x.Kind, y.Kind) })
	return out
}

func levelRows(p *AppPart) []LevelOut {
	out := []LevelOut{}
	for k, n := range p.Levels {
		out = append(out, LevelOut{k.Service, k.Level, n})
	}
	slices.SortFunc(out, func(x, y LevelOut) int {
		return cmp.Or(strings.Compare(x.Service, y.Service), strings.Compare(x.Level, y.Level))
	})
	return out
}

func report(o *Options) (*Report, error) {
	a, err := readAccess(o)
	if err != nil {
		return nil, err
	}
	app, err := readApp(o)
	if err != nil {
		return nil, err
	}
	users, err := readUsers(o.Dir + "/users.db")
	if err != nil {
		return nil, err
	}
	var requests, inDB int64
	for _, r := range a.Routes {
		requests += r.Requests
	}
	for id := range a.Users {
		if _, ok := users[id]; ok {
			inDB++
		}
	}
	return &Report{
		Summary: Summary{AccessLines: a.Lines, BadAccessLines: a.Bad, BotRequests: a.Bots, FilteredOut: a.Skipped,
			Requests: requests, AppLines: app.Lines, BadAppLines: app.Bad, UsersSeen: int64(len(a.Users)), UsersInDB: inDB},
		Status:       statusRows(a),
		Routes:       routeRows(a, o.Routes),
		Hours:        hourRows(a),
		TopUsers:     userRows(a, users, o.Top),
		Plans:        planRows(a, users),
		Countries:    countryRows(a, users, o.Top),
		Sessions:     sessionRows(a),
		Timeouts:     timeoutRows(app),
		FailedLogins: loginRows(app, o.Top),
		SlowQueries:  slowRows(app),
		Levels:       levelRows(app),
	}, nil
}

func main() {
	o, err := parseOptions(os.Args[1:])
	if err == nil {
		var r *Report
		if r, err = report(&o); err == nil {
			enc := json.NewEncoder(os.Stdout)
			enc.SetEscapeHTML(false)
			enc.SetIndent("", "  ")
			err = enc.Encode(r)
		}
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "Error:", err)
		os.Exit(1)
	}
}
