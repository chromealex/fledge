// Formats a million times in UTC; prints the total length and the last text.
const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const two = n => String(n).padStart(2, "0");
let total = 0;
let last = "";
for (let i = 0; i < 1000000; i++) {
    const d = new Date(1700000000000 + i * 7919123);
    const y = d.getUTCFullYear();
    const yday = Math.floor((Date.UTC(y, d.getUTCMonth(), d.getUTCDate()) - Date.UTC(y, 0, 1)) / 86400000) + 1;
    last = `${y}-${two(d.getUTCMonth() + 1)}-${two(d.getUTCDate())}T${two(d.getUTCHours())}:${two(d.getUTCMinutes())}:${two(d.getUTCSeconds())}` +
        ` ${DAYS[d.getUTCDay()]} ${MONTHS[d.getUTCMonth()]} ${String(yday).padStart(3, "0")}`;
    total += last.length;
}
console.log(total + "\n" + last);
