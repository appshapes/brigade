//go:build !windows

package e2e

import (
	"os"
	"strconv"
	"strings"
	"testing"
)

// serverReleaseVar is the version of the released server that serverBinVar
// names, "0.19.0". scripts/ci/versions-apart.sh sets it (work item 741);
// without it the server is this tree's own, which has everything.
const serverReleaseVar = "BRIGADE_E2E_SERVER_RELEASE"

// needsServer leaves the test out where the server is a released one from
// before version, the first that has what the test asks of a server.
func needsServer(t *testing.T, version string) {
	t.Helper()
	if release := os.Getenv(serverReleaseVar); release != "" && isBefore(release, version) {
		t.Skip("needs a server from " + version + " on, and this one is " + release)
	}
}

// isBefore compares two versions of three numbers.
func isBefore(a, b string) bool {
	x, y := strings.Split(a, "."), strings.Split(b, ".")
	for i := range min(len(x), len(y)) {
		m, errM := strconv.Atoi(x[i])
		n, errN := strconv.Atoi(y[i])
		if errM != nil || errN != nil || m != n {
			return errM == nil && errN == nil && m < n
		}
	}
	return false
}

func TestIsBefore(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		a, b string
		want bool
	}{{"0.9.0", "0.10.0", true}, {"0.19.0", "0.74.0", true}, {"0.74.0", "0.74.0", false}, {"0.74.1", "0.74.0", false}, {"1.0.0", "0.74.0", false}, {"0.17.9", "0.18.0", true}} {
		if got := isBefore(c.a, c.b); got != c.want {
			t.Errorf("isBefore(%s, %s) = %v", c.a, c.b, got)
		}
	}
}
