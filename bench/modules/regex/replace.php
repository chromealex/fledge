<?php
$text = file_get_contents($argv[1] . "/log.txt");
echo strlen(preg_replace('/\w+@example\.com/', "<email>", $text)), "\n";
