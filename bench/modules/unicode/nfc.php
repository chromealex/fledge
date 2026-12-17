<?php
// NFC of 16 MB of decomposed text; prints the length in bytes.
echo strlen(Normalizer::normalize(file_get_contents($argv[1] . "/nfd.txt"), Normalizer::FORM_C)), "\n";
