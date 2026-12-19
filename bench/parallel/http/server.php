<?php
// The http workload in PHP: THREADS processes (pcntl_fork) sharing one listening socket, each a stream_select loop
// with HTTP/1.1 keep-alive (php -S closes every connection, see README). Usage: php server.php PORT
$server = stream_socket_server("tcp://127.0.0.1:" . $argv[1], $errno, $errstr);
stream_set_blocking($server, false);
$threads = (int)(getenv("THREADS") ?: 28);
$response = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 13\r\n\r\nHello, World!";
for ($i = 1; $i < $threads; $i++) {
    if (pcntl_fork() === 0) break;  // the parent serves too
}
$clients = [];
$buf = [];
while (true) {
    $read = $clients;
    $read[] = $server;
    $w = $e = null;
    if (stream_select($read, $w, $e, null) === false) continue;
    foreach ($read as $s) {
        if ($s === $server) {
            while ($c = @stream_socket_accept($server, 0)) {
                stream_set_blocking($c, false);
                $clients[(int)$c] = $c;
                $buf[(int)$c] = "";
            }
            continue;
        }
        $id = (int)$s;
        $d = fread($s, 65536);
        if ($d === "" || $d === false) {
            if (feof($s)) { fclose($s); unset($clients[$id], $buf[$id]); }
            continue;
        }
        $buf[$id] .= $d;
        $out = "";
        while (($end = strpos($buf[$id], "\r\n\r\n")) !== false) {
            $buf[$id] = substr($buf[$id], $end + 4);
            $out .= $response;
        }
        if ($out !== "") fwrite($s, $out);
    }
}
