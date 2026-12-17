<?php
// vector workloads in PHP with a small readonly Vec3 class and 4x4 arrays; see vec.fdg.
final class V3 {
    public function __construct(public float $x, public float $y, public float $z) {}
    public function add(V3 $b): V3 { return new V3($this->x + $b->x, $this->y + $b->y, $this->z + $b->z); }
    public function sub(V3 $b): V3 { return new V3($this->x - $b->x, $this->y - $b->y, $this->z - $b->z); }
    public function scale(float $s): V3 { return new V3($this->x * $s, $this->y * $s, $this->z * $s); }
    public function dot(V3 $b): float { return $this->x * $b->x + $this->y * $b->y + $this->z * $b->z; }
    public function cross(V3 $b): V3 { return new V3($this->y * $b->z - $this->z * $b->y, $this->z * $b->x - $this->x * $b->z, $this->x * $b->y - $this->y * $b->x); }
    public function normalize(): V3 { $l = sqrt($this->dot($this)); return $l == 0 ? $this : $this->scale(1.0 / $l); }
}
function matmul(array $a, array $b): array {
    $r = [];
    for ($c = 0; $c < 4; $c++)
        for ($k = 0; $k < 4; $k++)
            $r[$c * 4 + $k] = $a[$k] * $b[$c * 4] + $a[4 + $k] * $b[$c * 4 + 1] + $a[8 + $k] * $b[$c * 4 + 2] + $a[12 + $k] * $b[$c * 4 + 3];
    return $r;
}
function rotation(float $x, float $y, float $z, float $w): array {
    $x2 = $x + $x; $y2 = $y + $y; $z2 = $z + $z;
    $xx = $x * $x2; $xy = $x * $y2; $xz = $x * $z2; $yy = $y * $y2; $yz = $y * $z2; $zz = $z * $z2;
    $wx = $w * $x2; $wy = $w * $y2; $wz = $w * $z2;
    return [1 - ($yy + $zz), $xy + $wz, $xz - $wy, 0, $xy - $wz, 1 - ($xx + $zz), $yz + $wx, 0, $xz + $wy, $yz - $wx, 1 - ($xx + $yy), 0, 0, 0, 0, 1];
}
function look_at(V3 $eye, V3 $target, V3 $up): array {
    $f = $target->sub($eye)->normalize(); $s = $f->cross($up)->normalize(); $u = $s->cross($f);
    return [$s->x, $u->x, -$f->x, 0, $s->y, $u->y, -$f->y, 0, $s->z, $u->z, -$f->z, 0, -$s->dot($eye), -$u->dot($eye), $f->dot($eye), 1];
}
function particles(int $n, int $steps): void {
    $pos = []; $vel = [];
    for ($i = 0; $i < $n; $i++) { $pos[] = new V3($i * 0.001, 1.0 + $i * 0.0001, -$i * 0.002); $vel[] = new V3(1.0, $i * 0.0003, 0.5); }
    $g = new V3(0.0, -9.81, 0.0); $dt = 0.001;
    for ($s = 0; $s < $steps; $s++)
        for ($i = 0; $i < $n; $i++) {
            $v = $vel[$i]->add($g->scale($dt));
            $v = $v->sub($v->normalize()->scale(0.01 * $dt * $v->dot($v)));
            $p = $pos[$i]->add($v->scale($dt));
            if ($p->y < 0) { $p = new V3($p->x, -$p->y, $p->z); $v = new V3($v->x, -$v->y * 0.9, $v->z); }
            $vel[$i] = $v; $pos[$i] = $p;
        }
    $sum = new V3(0.0, 0.0, 0.0);
    foreach ($pos as $p) $sum = $sum->add($p);
    echo (int)($sum->x * 1000.0), " ", (int)($sum->y * 1000.0), " ", (int)($sum->z * 1000.0), "\n";
}
function transform(int $n, int $frames): void {
    $pts = [];
    for ($i = 0; $i < $n; $i++) $pts[] = new V3($i * 0.0001 - 5.0, ($i % 100) * 0.1 - 5.0, ($i % 37) * 0.2 - 3.0);
    $axis = (new V3(0.3, 1.0, 0.2))->normalize();
    $t0 = 1.0 / tan(0.5); $r0 = 1.0 / (0.1 - 100.0);
    $proj = [$t0 / (16.0 / 9.0), 0, 0, 0, 0, $t0, 0, 0, 0, 0, (0.1 + 100.0) * $r0, -1, 0, 0, 2.0 * 0.1 * 100.0 * $r0, 0];
    $acc = 0.0;
    for ($fr = 0; $fr < $frames; $fr++) {
        $t = $fr * 0.01; $s = sin($t * 0.5);
        $model = matmul([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.0, 0.0, -10.0 - $t, 1], rotation($axis->x * $s, $axis->y * $s, $axis->z * $s, cos($t * 0.5)));
        $a = matmul($proj, matmul(look_at(new V3($t, 2.0, 5.0), new V3(0.0, 0.0, -10.0), new V3(0.0, 1.0, 0.0)), $model));
        foreach ($pts as $p) {
            $x = $a[0] * $p->x + $a[4] * $p->y + $a[8] * $p->z + $a[12];
            $y = $a[1] * $p->x + $a[5] * $p->y + $a[9] * $p->z + $a[13];
            $z = $a[2] * $p->x + $a[6] * $p->y + $a[10] * $p->z + $a[14];
            $w = $a[3] * $p->x + $a[7] * $p->y + $a[11] * $p->z + $a[15];
            if ($w != 1.0 && $w != 0.0) { $x /= $w; $y /= $w; $z /= $w; }
            $acc += $x + $y + $z;
        }
    }
    echo (int)($acc * 1000.0), "\n";
}
[$work, $n, $k] = [$argv[1], (int)$argv[2], (int)$argv[3]];
$work === "particles" ? particles($n, $k) : transform($n, $k);
