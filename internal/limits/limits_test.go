package limits_test

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/printer"
	"go/token"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/testutil"
)

// TestTheShippedLimits holds every limit as it ships. It reads the source, so that it says the same in a program with the tag and in one
// without: a constant with limits.Times in it, and the number it is multiplied with.
func TestTheShippedLimits(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	var found []string
	for _, dir := range []string{"internal", "cmd"} {
		err := filepath.WalkDir(filepath.Join(root, dir), func(path string, entry fs.DirEntry, err error) error {
			if err != nil || entry.IsDir() || !strings.HasSuffix(path, ".go") || strings.HasSuffix(path, "_test.go") {
				return err
			}
			of, err := limitsOf(path)
			if err != nil {
				return err
			}
			name, err := filepath.Rel(root, path)
			for _, one := range of {
				found = append(found, filepath.ToSlash(filepath.Dir(name))+" "+one)
			}
			return err
		})
		if err != nil {
			t.Fatal(err)
		}
	}
	slices.Sort(found)
	kept, err := os.ReadFile(filepath.Join("testdata", "shipped.txt"))
	if err != nil {
		t.Fatal(err)
	}
	listed := strings.Split(strings.TrimSpace(strings.ReplaceAll(string(kept), "\r\n", "\n")), "\n")
	for _, one := range found {
		if !slices.Contains(listed, one) {
			t.Errorf("not in testdata/shipped.txt: %s", one)
		}
	}
	for _, one := range listed {
		if !slices.Contains(found, one) {
			t.Errorf("in testdata/shipped.txt and not in the source: %s", one)
		}
	}
}

// TestWhatShipsHasTheLimitsAsTheyAreWritten reads shipped.go too, which a program with the tag does not hold: the numbers of the list ship only
// while Times is 1 there, and a file is safe from a power cut only while its flush is the full one.
func TestWhatShipsHasTheLimitsAsTheyAreWritten(t *testing.T) {
	t.Parallel()
	text, err := os.ReadFile("shipped.go")
	if err != nil {
		t.Fatal(err)
	}
	shipped := strings.ReplaceAll(string(text), "\r\n", "\n")
	for _, want := range []string{
		"//go:build !longlimits\n", "\tTimes = 1\n", "\tTag = \"\"\n", "func Flush(f *os.File) error { return f.Sync() }\n",
	} {
		if strings.Count(shipped, want) != 1 {
			t.Errorf("shipped.go has to have this line once: %q", want)
		}
	}
}

// limitsOf lists the limits of a file. limits.Times anywhere but in a constant that the file's top level declares is an error, because this
// test would not see its number.
func limitsOf(path string) ([]string, error) {
	files := token.NewFileSet()
	file, err := parser.ParseFile(files, path, nil, parser.SkipObjectResolution)
	if err != nil {
		return nil, err
	}
	var found []string
	named := 0
	for _, decl := range file.Decls {
		consts, ok := decl.(*ast.GenDecl)
		if !ok || consts.Tok != token.CONST {
			continue
		}
		for _, spec := range consts.Specs {
			value := spec.(*ast.ValueSpec) //nolint:forcetypeassert // a const declaration holds nothing else
			for nth, of := range value.Values {
				if uses(of) == 0 {
					continue
				}
				named += uses(of)
				var said strings.Builder
				if err := printer.Fprint(&said, files, of); err != nil {
					return nil, err
				}
				found = append(found, value.Names[nth].Name+" = "+strings.ReplaceAll(said.String(), "limits.Times * ", ""))
			}
		}
	}
	if all := uses(file); all != named {
		return nil, fmt.Errorf("%s: limits.Times stands %d times outside a constant of the file's top level", path, all-named)
	}
	return found, nil
}

func uses(in ast.Node) int {
	count := 0
	ast.Inspect(in, func(node ast.Node) bool {
		if of, ok := node.(*ast.SelectorExpr); ok && of.Sel.Name == "Times" {
			if from, ok := of.X.(*ast.Ident); ok && from.Name == "limits" {
				count++
			}
		}
		return true
	})
	return count
}

// TestFlush holds that both kinds of flush take a file and a folder, and say what went wrong.
func TestFlush(t *testing.T) {
	t.Parallel()
	file, err := os.Create(filepath.Join(t.TempDir(), "written"))
	if err != nil {
		t.Fatal(err)
	}
	if err := limits.Flush(file); err != nil {
		t.Errorf("a file: %v", err)
	}
	if err := file.Close(); err != nil {
		t.Fatal(err)
	}
	if err := limits.Flush(file); err == nil {
		t.Error("a closed file was flushed")
	}
}

// TestTheTagGoesWithTheLimits holds that a program says which of the two it is.
func TestTheTagGoesWithTheLimits(t *testing.T) {
	t.Parallel()
	if want := map[string]int{"": 1, "longlimits": 20}[limits.Tag]; limits.Times != want {
		t.Errorf("built with the tag %q, and the limits are multiplied with %d", limits.Tag, limits.Times)
	}
}
