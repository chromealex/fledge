<?php
// Walks a tree of 20,000 files; prints their number and total size.
$n = 0;
$total = 0;
$files = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($argv[1] . "/tree", FilesystemIterator::SKIP_DOTS));
foreach ($files as $f) {
    if ($f->isFile()) {
        $n++;
        $total += $f->getSize();
    }
}
echo $n, " ", $total, "\n";
