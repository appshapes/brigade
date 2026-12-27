// Command brigade-brand makes every file of Brigade's logo from the masters
// in brand/masters, and checks that none is stale (work item 621;
// internal/brandset). `make brand` and `make brand-check` run it.
//
//	brigade-brand write   write the set below brand/
//	brigade-brand check   exit 1 when a file is not what the masters make
//
// The command is DEV-ONLY and never shipped; `make build` does not build it.
package main

import (
	"fmt"
	"os"

	"github.com/appshapes/brigade/internal/brandset"
)

func main() {
	os.Exit(run(os.Args[1:]))
}

func run(args []string) int {
	root, err := os.Getwd()
	if err != nil {
		fmt.Fprintln(os.Stderr, "brigade-brand:", err)
		return 2
	}
	switch {
	case len(args) == 1 && args[0] == "check":
		stale, err := brandset.Check(root)
		if err != nil {
			fmt.Fprintln(os.Stderr, "brigade-brand:", err)
			return 2
		}
		for _, s := range stale {
			fmt.Fprintf(os.Stderr, "brigade-brand: %s\n", s)
		}
		if len(stale) > 0 {
			fmt.Fprintln(os.Stderr, "brigade-brand: run `make brand` and commit what it writes")
			return 1
		}
		fmt.Fprintln(os.Stdout, "brand-check: ok")
		return 0
	case len(args) == 1 && args[0] == "write":
		changed, foreign, err := brandset.Write(root)
		if err != nil {
			fmt.Fprintln(os.Stderr, "brigade-brand:", err)
			return 2
		}
		for _, p := range changed {
			fmt.Fprintln(os.Stdout, "wrote", p)
		}
		for _, p := range foreign {
			fmt.Fprintf(os.Stderr, "brigade-brand: %s is not a file of the set and is left as it is: move it, or delete it, and `make brand-check` is content\n", p)
		}
		fmt.Fprintf(os.Stdout, "brand: %d written\n", len(changed))
		return 0
	}
	fmt.Fprintln(os.Stderr, "usage: brigade-brand write | check")
	return 2
}
