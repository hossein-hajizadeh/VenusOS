# C# example

`cscalc` is a calculator: `cscalc "2 + 3 * 4"`, or one expression a line. .NET 8 builds it for
WebAssembly (WASI), and VenusOS runs it with the `wasm` program and .NET's own runtime. Starting
takes about 40 seconds; after that it answers at once.

## Build

Needs the .NET 8 SDK with one workload:

```sh
dotnet workload install wasi-experimental-net8
```

From the top folder of the repository; `cscalc.dll` ends up in `target/examples/csharp/cscalc/`:

```sh
make cs-examples
```

By hand, in this folder:

```sh
dotnet build -c Release cscalc
```

`make apps-iso` puts it on the apps CD, with the runtime. A new program: add a folder `<name>/`
with `<name>.csproj` here and its name to `CS_APPS` in the `Makefile`.
