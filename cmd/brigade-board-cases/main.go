// Command brigade-board-cases writes what holds the Rust copy of the Brigade
// Board's rules to the Go one (work item 582, ADR 0055;
// internal/boardcases). `make board-cases` and `make server-test` run it.
//
//	brigade-board-cases write                          answer every committed case again, and write the Unicode hashes and the Rust tables
//	brigade-board-cases random [--count <n>] [--seed <s>] <file>   write random cases, one a line, and print their seed
//	brigade-board-cases random --seed <s> --only <n>   print one of them as a committed case is written
package main

import (
	"bufio"
	"bytes"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"sync"
	"sync/atomic"

	"github.com/appshapes/brigade/internal/boardcases"
)

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "brigade-board-cases:", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	switch {
	case len(args) == 1 && args[0] == "write":
		return write()
	case len(args) > 1 && args[0] == "random":
		return random(args[1:])
	}
	return errors.New("usage: brigade-board-cases write | random [--count <n>] [--seed <s>] <file> | random --seed <s> --only <n>")
}

// inScratch runs f with a new empty directory, which it then removes.
func inScratch(f func(dir string) error) error {
	dir, err := os.MkdirTemp("", "brigade-board-")
	if err != nil {
		return err
	}
	return errors.Join(f(dir), os.RemoveAll(dir))
}

func write() error {
	paths, err := boardcases.Paths(".")
	if err != nil {
		return err
	}
	written := 0
	put := func(path string, data []byte) error {
		had, err := os.ReadFile(path) //nolint:gosec // a file of this repository
		if err == nil && bytes.Equal(had, data) {
			return nil
		}
		written++
		fmt.Fprintln(os.Stdout, "wrote", path)
		return os.WriteFile(path, data, 0o644) //nolint:gosec // a committed file, as git writes it
	}
	for _, path := range paths {
		c, err := boardcases.Read(path)
		if err != nil {
			return err
		}
		if err := inScratch(c.Answer); err != nil {
			return fmt.Errorf("%s: %w", path, err)
		}
		data, err := c.Bytes()
		if err != nil {
			return err
		}
		if err := put(path, data); err != nil {
			return err
		}
	}
	facts, err := boardcases.Unicode()
	if err != nil {
		return err
	}
	if err := errors.Join(put(filepath.FromSlash(boardcases.UnicodePath), facts), put(filepath.FromSlash(boardcases.TablesPath), boardcases.Tables())); err != nil {
		return err
	}
	fmt.Fprintf(os.Stdout, "board-cases: %d cases, %d files written\n", len(paths), written)
	return nil
}

func random(args []string) error {
	flags := flag.NewFlagSet("random", flag.ContinueOnError)
	count := flags.Int("count", 1500, "how many cases")
	seed := flags.Uint64("seed", 0, "the seed; a new one when absent")
	only := flags.Int("only", -1, "print this one case")
	if err := flags.Parse(args); err != nil {
		return err
	}
	if *only >= 0 {
		return inScratch(func(dir string) error {
			c, err := boardcases.Random(*seed, *only, dir)
			if err != nil {
				return err
			}
			data, err := c.Bytes()
			if err != nil {
				return err
			}
			_, err = os.Stdout.Write(data)
			return err
		})
	}
	if flags.NArg() != 1 {
		return errors.New("random takes the file to write")
	}
	if *seed == 0 {
		var raw [4]byte
		if _, err := rand.Read(raw[:]); err != nil {
			return err
		}
		*seed = uint64(binary.BigEndian.Uint32(raw[:])) + 1
	}
	fmt.Fprintf(os.Stdout, "random boards: seed %d, %d cases\n", *seed, *count)
	lines, err := cases(*seed, *count)
	if err != nil {
		return err
	}
	f, err := os.Create(flags.Arg(0))
	if err != nil {
		return err
	}
	w := bufio.NewWriter(f)
	for _, line := range lines {
		if _, err := w.Write(line); err != nil {
			return errors.Join(err, f.Close())
		}
	}
	return errors.Join(w.Flush(), f.Close())
}

// cases is the first count cases of seed, each on a line of its own, made by
// a few workers: the time goes into small files, and more of them gain nothing.
func cases(seed uint64, count int) ([][]byte, error) {
	lines := make([][]byte, count)
	errs := make([]error, 4)
	var next atomic.Int64
	var wg sync.WaitGroup
	for worker := range errs {
		wg.Go(func() {
			for n := int(next.Add(1)) - 1; n < count && errs[worker] == nil; n = int(next.Add(1)) - 1 {
				errs[worker] = inScratch(func(dir string) error {
					c, err := boardcases.Random(seed, n, dir)
					if err != nil {
						return fmt.Errorf("board %d of seed %d: %w", n, seed, err)
					}
					lines[n], err = c.Line()
					return err
				})
			}
		})
	}
	wg.Wait()
	return lines, errors.Join(errs...)
}
