// A JavaScript program for VenusOS: type `js_demo` (or `js /media/cdrom/apps/js_demo.js`).
// The `js` program (rust_apps/src/bin/js.rs) runs it with QuickJS.

console.log("Hello from JavaScript on VenusOS!");
console.log("arguments:", scriptArgs);

// Classes, closures, arrays and JSON work as in a browser or Node.
class Point {
    constructor(x, y) {
        this.x = x;
        this.y = y;
    }
    length() {
        return Math.sqrt(this.x * this.x + this.y * this.y);
    }
}
console.log("length of (3, 4):", new Point(3, 4).length());

const primes = [];
for (let n = 2; primes.length < 10; n++) {
    if (primes.every((p) => n % p !== 0)) primes.push(n);
}
console.log("first primes:", primes.join(" "));
console.log("as JSON:", { name: "venus", primes: primes.slice(0, 3) });

// Files: write one, read it back.
writeFile("/tmp/from-js.txt", "written by js_demo.js\n");
console.log("read back:", readFile("/tmp/from-js.txt").trim());

// Promises and async functions run before the program ends.
const later = async (value) => value * 2;
later(21).then((value) => console.log("async result:", value));
