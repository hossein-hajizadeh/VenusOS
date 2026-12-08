;; A WebAssembly module in text form, with no WASI: "wasm add.wat add 2 3" prints 5.
(module
  (func (export "add") (param i32 i32) (result i32)
    local.get 0
    local.get 1
    i32.add)
  ;; n! with a loop, in 64 bits: "wasm add.wat factorial 20"
  (func (export "factorial") (param $n i64) (result i64)
    (local $result i64)
    (local.set $result (i64.const 1))
    (block $done
      (loop $next
        (br_if $done (i64.le_s (local.get $n) (i64.const 1)))
        (local.set $result (i64.mul (local.get $result) (local.get $n)))
        (local.set $n (i64.sub (local.get $n) (i64.const 1)))
        (br $next)))
    (local.get $result)))
