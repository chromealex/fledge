<?php
// The llm benchmark in PHP: curl and json_decode. `client.php URL calls N` or `client.php URL stream`.
[$url, $mode] = [$argv[1], $argv[2]];
$c = curl_init($url . "/v1/messages");
curl_setopt_array($c, [CURLOPT_POST => true, CURLOPT_HTTPHEADER => ["content-type: application/json", "x-api-key: bench", "anthropic-version: 2026-10-21"]]);
function body($prompt, $stream) {
    $b = ["model" => "claude-opus-5-5", "max_tokens" => 16000, "messages" => [["role" => "user", "content" => $prompt]]];
    if ($stream) $b["stream"] = true;
    return json_encode($b);
}
if ($mode === "calls") {
    $total = 0;
    curl_setopt($c, CURLOPT_RETURNTRANSFER, true);
    for ($i = 0; $i < (int)$argv[3]; $i++) {
        curl_setopt($c, CURLOPT_POSTFIELDS, body("Say hello.", false));
        $r = curl_exec($c);
        if (curl_getinfo($c, CURLINFO_RESPONSE_CODE) != 200) exit("failed\n");
        $v = json_decode($r, true);
        $text = "";
        foreach ($v["content"] as $b) if ($b["type"] === "text") $text .= $b["text"];
        $total += strlen($text) + $v["usage"]["output_tokens"];
    }
    echo $total, "\n";
} else {
    $rest = ""; $parts = []; $counted = 0; $out = 0;
    $line = function ($l) use (&$parts, &$counted, &$out) {
        if (strncmp($l, "data:", 5) !== 0) return;
        $v = json_decode(substr($l, 5), true);
        if ($v["type"] === "content_block_delta" && $v["delta"]["type"] === "text_delta") {
            $parts[] = $v["delta"]["text"];
            $counted += strlen($v["delta"]["text"]);
        } elseif ($v["type"] === "message_delta") $out = $v["usage"]["output_tokens"];
        elseif ($v["type"] === "error") exit("stream error\n");
    };
    curl_setopt($c, CURLOPT_POSTFIELDS, body("Write a long text.", true));
    curl_setopt($c, CURLOPT_WRITEFUNCTION, function ($c, $data) use (&$rest, $line) {
        $lines = explode("\n", $rest . $data);
        $rest = array_pop($lines);
        foreach ($lines as $l) $line($l);
        return strlen($data);
    });
    curl_exec($c);
    $line($rest);
    echo $counted + strlen(implode("", $parts)) + $out, "\n";
}
