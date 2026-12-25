// Command brigade-projects is the brigade binary with the commands of work
// item 579, for whoever tries them before the last part of that work has
// landed: `go run ./cmd/brigade-projects project`. It is not shipped, and
// goes with that part.
package main

import (
	"os"

	"github.com/appshapes/brigade/internal/app"
	"github.com/appshapes/brigade/internal/cli"
)

func main() {
	cli.OfferProjects()
	os.Exit(app.Run(os.Args[1:], os.Stdin, os.Stdout, os.Stderr, os.Environ()))
}
