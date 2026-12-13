# C++ example

`cpp_hello` uses `iostream`, `std::string`, `std::vector` and a class. It is built with the
system's own `g++` and glibc, because the C++ library that comes with `g++` is built for glibc.

## Build

From the top folder of the repository; it ends up in `target/examples/cpp/`:

```sh
make cpp-examples
```

By hand, in this folder:

```sh
g++ -static-pie -O2 -s -o cpp_hello cpp_hello.cpp
```

`make apps-iso` puts it on the apps CD. A new program: add `<name>.cpp` here and its name to
`CPP_APPS` in the `Makefile`.
