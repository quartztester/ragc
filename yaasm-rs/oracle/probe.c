/* argv probe for the stock yaASM oracle.
 * build.sh compiles stock/yaASM.c with -Dmain=stock_main alongside this
 * file, so `./yaasm-probe --input=Deck.obc ...` behaves exactly like the
 * stock binary (same streams, same yaASM.bin, same exit code). */
#undef main
int stock_main(int argc, char *argv[]);
int main(int argc, char *argv[]) { return stock_main(argc, argv); }
