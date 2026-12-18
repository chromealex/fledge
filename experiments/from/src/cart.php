<?php
// Shopping cart: catalog, cart lines, coupons, tax and a receipt; invalid actions are reported.

class CartException extends Exception {}

class Product {
    public function __construct(public string $sku, public string $name, public int $price, public int $stock) {}
}

class Cart {
    private array $lines = [];
    private ?string $coupon = null;

    public function __construct(private array $catalog) {}

    public function add(string $sku, int $qty): void {
        if (!isset($this->catalog[$sku])) {
            throw new CartException("unknown product $sku");
        }
        $p = $this->catalog[$sku];
        $have = $this->lines[$sku] ?? 0;
        if ($have + $qty > $p->stock) {
            throw new CartException("only {$p->stock} of {$p->name} left");
        }
        $this->lines[$sku] = $have + $qty;
    }

    public function remove(string $sku): void {
        if (!array_key_exists($sku, $this->lines)) {
            throw new CartException("$sku is not in the cart");
        }
        unset($this->lines[$sku]);
    }

    public function useCoupon(string $code): void {
        $valid = ['SAVE10' => 10, 'HALF' => 50];
        if (!isset($valid[$code])) {
            throw new CartException("coupon $code is not valid");
        }
        $this->coupon = $code;
    }

    public function subtotal(): int {
        $sum = 0;
        foreach ($this->lines as $sku => $qty) {
            $sum += $this->catalog[$sku]->price * $qty;
        }
        return $sum;
    }

    public function receipt(): array {
        $rows = [];
        foreach ($this->lines as $sku => $qty) {
            $p = $this->catalog[$sku];
            $rows[] = sprintf("%-8s x%d %8s", $p->name, $qty, money($p->price * $qty));
        }
        sort($rows);
        $sub = $this->subtotal();
        $off = 0;
        if ($this->coupon === 'SAVE10') {
            $off = intdiv($sub, 10);
        } elseif ($this->coupon === 'HALF' && $sub > 5000) {
            $off = intdiv($sub, 2);
        }
        $tax = intdiv(($sub - $off) * 8, 100);
        $rows[] = "subtotal " . money($sub);
        if ($off > 0) {
            $rows[] = "discount -" . money($off);
        }
        $rows[] = "tax      " . money($tax);
        $rows[] = "total    " . money($sub - $off + $tax);
        return $rows;
    }
}

function money(int $cents): string {
    return sprintf("%d.%02d", intdiv($cents, 100), $cents % 100);
}

$catalog = [];
foreach ([['A1', 'pen', 150, 10], ['B2', 'notebook', 499, 3], ['C3', 'lamp', 2599, 1], ['D4', 'chair', 8900, 2]] as [$sku, $name, $price, $stock]) {
    $catalog[$sku] = new Product($sku, $name, $price, $stock);
}

$cart = new Cart($catalog);
$actions = [
    ['add', 'A1', 4], ['add', 'B2', 2], ['add', 'C3', 2], ['add', 'Z9', 1], ['add', 'B2', 1],
    ['remove', 'C3', 0], ['add', 'D4', 1], ['coupon', 'FREE', 0], ['coupon', 'SAVE10', 0],
];
$failed = 0;
foreach ($actions as [$what, $arg, $n]) {
    try {
        match ($what) {
            'add' => $cart->add($arg, $n),
            'remove' => $cart->remove($arg),
            'coupon' => $cart->useCoupon($arg),
        };
    } catch (CartException $e) {
        $failed++;
        echo "error: " . $e->getMessage() . "\n";
    }
}
echo implode("\n", $cart->receipt()) . "\n";
$names = array_map(fn($p) => strtoupper($p->name), array_filter($catalog, fn($p) => $p->price < 1000));
echo "cheap: " . implode(", ", $names) . "; failed actions: $failed\n";
