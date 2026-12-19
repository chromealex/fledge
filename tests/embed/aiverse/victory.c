/* Runs the Fledge port of AIVERSE victory.lua (victory.fdg) on the matches of victory.txt and prints what it
 * decides; victory_lua.lua does the same with the original script. tests/embed_aiverse.sh compares them.
 * Usage: victory DIR [jit] */
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "fledge.h"

typedef struct { int32_t slot, team, presence, tickets, territory; bool alive, wave; } Player;
typedef struct { int32_t limit_ticks; double share; bool any_key_type, key_loses, team_elimination, territory_enabled; } Rules;

static Player ps[8];
static int np, winner_team = -1, total, match_no, tick;
static double scores[8];
static char *slurp(const char *dir, const char *name) {
    char path[1024];
    snprintf(path, sizeof path, "%s/%s", dir, name);
    FILE *f = fopen(path, "rb");
    if (!f) { printf("cannot read %s\n", path); exit(1); }
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *s = malloc((size_t)n + 1);
    if (fread(s, 1, (size_t)n, f) != (size_t)n) exit(1);
    s[n] = 0;
    fclose(f);
    return s;
}
static fledge_value h_winner(void *u, const fledge_value *a, int32_t n) { (void)u; (void)a; (void)n; return fledge_int(winner_team); }
static fledge_value h_raid(void *u, const fledge_value *a, int32_t n) { (void)u; (void)a; (void)n; return fledge_bool(0); }
static fledge_value h_defeat(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    for (int i = 0; i < np; i++) if (ps[i].slot == a[0].i) ps[i].alive = false;
    printf("match %d tick %d: defeat %lld\n", match_no, tick, (long long)a[0].i);
    return fledge_none();
}
static fledge_value h_set_winner(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)n;
    winner_team = (int)a[0].i;
    printf("match %d tick %d: winner %d\n", match_no, tick, winner_team);
    return fledge_none();
}
static fledge_value h_score(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_float(scores[a[0].i & 7]); }
static fledge_value h_total(void *u, const fledge_value *a, int32_t n) { (void)u; (void)a; (void)n; return fledge_int(total); }
/* the tickets of a team: those of its first player that has some (-1: none) */
static int team_tickets(int64_t team) { for (int i = 0; i < np; i++) if (ps[i].team == team && ps[i].tickets >= 0) return ps[i].tickets; return -1; }
static fledge_value h_has_tickets(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_bool(team_tickets(a[0].i) >= 0); }
static fledge_value h_tickets(void *u, const fledge_value *a, int32_t n) { (void)u; (void)n; return fledge_int(team_tickets(a[0].i)); }
static fledge_value h_wave_team(void *u, const fledge_value *a, int32_t n) {
    (void)u; (void)a; (void)n;
    for (int i = 0; i < np; i++) if (ps[i].wave) return fledge_int(ps[i].team);
    return fledge_int(0);
}

int main(int argc, char **argv) {
    fledge_context *c = fledge_context_new();
    if (argc > 2 && fledge_context_jit(c, 1)) return 3;
    if (fledge_type(c, "struct Player { slot, team, presence, tickets, territory: int, alive, wave: bool }") != sizeof(Player)) { printf("Player size\n"); return 1; }
    if (fledge_type(c, "struct Rules { limit_ticks: int, share: f64, any_key_type, key_loses, team_elimination, territory_enabled: bool }") != sizeof(Rules)) { printf("Rules size\n"); return 1; }
    fledge_context_host(c, "fn winner() -> int", h_winner, 0);
    fledge_context_host(c, "fn raid_active() -> bool", h_raid, 0);
    fledge_context_host(c, "fn defeat(slot: int)", h_defeat, 0);
    fledge_context_host(c, "fn set_winner(team: int)", h_set_winner, 0);
    fledge_context_host(c, "fn score(team: int) -> f64", h_score, 0);
    fledge_context_host(c, "fn territory_total() -> int", h_total, 0);
    fledge_context_host(c, "fn wave_team() -> int", h_wave_team, 0);
    fledge_context_host(c, "fn has_tickets(team: int) -> bool", h_has_tickets, 0);
    fledge_context_host(c, "fn tickets(team: int) -> int", h_tickets, 0);
    char *err = 0;
    fledge_program *p = fledge_context_compile(c, slurp(argv[1], "victory.fdg"), &err);
    if (!p) { printf("%s\n", err); return 1; }
    char *text = slurp(argv[1], "victory.txt"), *save = 0;
    char mode[32] = "";
    Rules rules = {0};
    struct { int tick, slot, value; char field[16]; } at[16];
    int nat = 0;
    for (char *line = strtok_r(text, "\n", &save); line; line = strtok_r(0, "\n", &save)) {
        char word[16];
        if (sscanf(line, "%15s", word) != 1) continue;
        if (!strcmp(word, "match")) {
            int elim, key, loses, terr;
            sscanf(line, "match %31s %d %d %d %d %d %lf", mode, &elim, &key, &loses, &terr, &rules.limit_ticks, &rules.share);
            rules.team_elimination = elim; rules.any_key_type = key; rules.key_loses = loses; rules.territory_enabled = terr;
            np = 0; nat = 0; total = 0; winner_team = -1; match_no++;
            memset(scores, 0, sizeof scores);
        } else if (!strcmp(word, "player")) {
            Player *q = &ps[np++];
            int wave;
            sscanf(line, "player %d %d %d %d %d %d", &q->slot, &q->team, &q->presence, &q->tickets, &q->territory, &wave);
            q->alive = true; q->wave = wave;
        } else if (!strcmp(word, "score")) {
            int t; double s;
            sscanf(line, "score %d %lf", &t, &s);
            scores[t & 7] = s;
        } else if (!strcmp(word, "total")) {
            sscanf(line, "total %d", &total);
        } else if (!strcmp(word, "at")) {
            sscanf(line, "at %d %d %15s %d", &at[nat].tick, &at[nat].slot, at[nat].field, &at[nat].value);
            nat++;
        } else if (!strcmp(word, "run")) {
            for (tick = 0; tick <= 60; tick += 10) {
                for (int k = 0; k < nat; k++) {
                    if (at[k].tick != tick) continue;
                    for (int i = 0; i < np; i++) {
                        if (ps[i].slot != at[k].slot) continue;
                        if (!strcmp(at[k].field, "presence")) ps[i].presence = at[k].value;
                        if (!strcmp(at[k].field, "territory")) ps[i].territory = at[k].value;
                        if (!strcmp(at[k].field, "tickets")) ps[i].tickets = at[k].value;
                    }
                }
                fledge_value a[4] = {fledge_int(tick), fledge_str(mode), fledge_struct(&rules), fledge_array(ps, np)};
                if (fledge_call(p, "victory", a, 4, 0, &err)) { printf("error: %s\n", err); return 1; }
            }
            printf("match %d (%s) ends: winner %d\n", match_no, mode, winner_team);
        }
    }
    fledge_free(p);
    return 0;
}
