<?php
// The benchmark server in PHP: stream_socket_server and stream_select, one process, HTTP/1.1 keep-alive.
// (php -S closes every connection and managed only about 100 requests/s under wrk here.) Usage: php server.php PORT
$server = stream_socket_server("tcp://0.0.0.0:" . $argv[1], $errno, $errstr);
stream_set_blocking($server, false);
$clients = [];
$buf = [];
function answer($target) {
    $u = parse_url($target);
    if ($u["path"] === "/items") {
        parse_str($u["query"] ?? "", $q);
        $n = intval($q["n"] ?? 10) ?: 10;
        $items = [];
        for ($i = 0; $i < $n; $i++) $items[] = ["id" => $i, "name" => "item $i", "price" => $i * 1.5, "tags" => ["a", "b"]];
        $body = json_encode($items, JSON_PRESERVE_ZERO_FRACTION);
        $kind = "application/json";
    } else {
        $body = "Hello, World!";
        $kind = "text/plain";
    }
    return "HTTP/1.1 200 OK\r\nContent-Type: $kind\r\nContent-Length: " . strlen($body) . "\r\n\r\n" . $body;
}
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
            $line = substr($buf[$id], 0, strpos($buf[$id], "\r\n"));
            $buf[$id] = substr($buf[$id], $end + 4);
            $out .= answer(explode(" ", $line)[1]);
        }
        if ($out !== "") fwrite($s, $out);
    }
}
