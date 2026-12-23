# limit.pl SECONDS COMMAND ARGS..: see limit.sh. After a timeout it says what the program did: the CPU time it used,
# its state, and where its threads are (macOS: `sample`, 2 s; Linux: gdb, if it is there, also with sudo where only an
# ancestor may look, else what the kernel says of each thread). So a hang (threads that wait for each other), an
# endless loop (as much CPU time as seconds) and a program that had no chance to run look different.
# Exit code: that of the command, 128 + N after signal N, 124 after a timeout, 127 if there is no such command.
use strict; use warnings;
my $secs = shift;
# descriptor 9 is the standard error of the test, see limit.sh; value_layouts.py has none
my $log; open($log, ">&=", 9) or open($log, ">&", \*STDERR) or die;
my $pid = fork; defined $pid or die "fork: $!";
if (!$pid) {
    no warnings;
    close $log; exec { $ARGV[0] } @ARGV; exit 127;
}

# The way to the place where most samples of each thread are, the innermost calls last; equal ones count together.
sub threads {
    my (%n, @order, @way, $col, $open);
    my $end = sub { if (@way) { my $w = join " > ", @way > 7 ? @way[-7 .. -1] : @way; $n{$w}++ or push @order, $w } @way = () };
    for (@_, "") {
        if (/^\s+\d+ Thread_/) { $end->(); ($col, $open) = (0, 1) }
        elsif ($open && /^([\s+!:|]*)\d+ (.+?)(?:  \(in|$)/ && length $1 > $col) { $col = length $1; push @way, $2 }
        else { $open = 0 }
    }
    $end->();
    return map { "$n{$_} thread" . ($n{$_} > 1 ? "s" : "") . ": $_" } @order;
}

# The same on Linux, as lines of gdb; `threads` cannot read them
sub linux_threads {
    my $pid = shift;
    my $gdb = "gdb -p $pid -batch -nx -ex 'set debuginfod enabled off' -ex 'thread apply all bt 12'";
    for my $how ("", "sudo -n ") {
        my @s = grep { /^(Thread \d|#\d)/ } split /\n/, `${how}timeout 60 $gdb 2>/dev/null` // "";
        return @s if @s;
    }
    my @s;
    for my $t (glob "/proc/$pid/task/*") {
        my @v = map { my $line = ""; if (open(my $f, "<", "$t/$_")) { $line = <$f> // ""; chomp $line } $line } qw(stat wchan syscall);
        push @s, "thread " . ($t =~ /(\d+)$/)[0] . ": state " . ($v[0] =~ /\) (\S)/ ? $1 : "?") . ", waits in " . ($v[1] || "?") . ", system call $v[2]";
    }
    return @s;
}

$SIG{ALRM} = sub {
    my $ps = `ps -o stat=,comm= -p $pid 2>/dev/null` // ""; $ps =~ s/^\s+|\s+$//g; $ps =~ s/\s+(.*\/)?/ /;
    my ($load) = (`uptime 2>/dev/null` // "") =~ /load averages?: (.*)/;
    my @s;
    if ($^O eq "darwin") {
        @s = split /\n/, `sample $pid 2 -mayDie 2>&1` // "";
        my ($from) = grep { $s[$_] =~ /^Call graph/ } 0 .. $#s;
        my ($to) = grep { $s[$_] =~ /^Total number/ } 0 .. $#s;
        @s = @s[$from + 1 .. ($to // @s) - 1] if defined $from;
    } elsif ($^O eq "linux") { @s = linux_threads($pid) }
    my @before = times;
    kill 9, $pid; waitpid $pid, 0;
    my @after = times;
    # Git Bash cannot tell the CPU time of a Windows program
    my $cpu = $^O =~ /msys|cygwin|MSWin/ ? "unknown" : sprintf "%.2f s", abs($after[2] + $after[3] - $before[2] - $before[3]);
    print $log "FAIL timeout after $secs s: @ARGV\n",
        "FAIL | CPU time $cpu" . ($ps ne "" ? ", state $ps" : "") . ($load ? ", load $load" : "") . "\n";
    my @t = $^O eq "darwin" ? threads(@s) : ();
    print $log "FAIL | $_\n" for @t > 6 ? (@t[0 .. 5], "and " . (@t - 6) . " more") : @t;
    print $log map { substr($_, 0, 200) . "\n" } @s > 60 ? @s[0 .. 59] : @s;
    exit 124;
};
# when the test is stopped itself, its program goes too
$SIG{$_} = sub { kill 9, $pid; exit 143 } for qw(TERM INT HUP);
alarm $secs;
1 while waitpid($pid, 0) == -1 && $!{EINTR};
alarm 0;
exit($? & 127 ? 128 + ($? & 127) : $? >> 8);
