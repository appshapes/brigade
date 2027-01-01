//go:build longlimits

package limits

const (
	// Times is what a limit is multiplied with.
	Times = 20
	// Tag is the build tag this program was built with, for a test that builds another one.
	Tag = "longlimits"
)
