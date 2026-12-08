# A script: run it by its name, "greet Venus", like a program.
# $1 is the first word after the name, $0 the script itself, $* all the words.
echo Hello $1, from the script $0.
echo All the arguments: $*
echo The programs are looked for in $PATH
