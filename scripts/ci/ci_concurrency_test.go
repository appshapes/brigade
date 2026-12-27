//go:build !windows

package ci_test

import (
	"strings"
	"testing"
)

// TestCIRunsOnMasterAreNeverCancelled holds ci.yml's concurrency (work item 449, the owner's ruling of
// 2026-11-24): a run on master has a group of its own, named by its run id, so a newer push neither cancels it
// nor leaves it waiting to be cancelled by a third; a pull request's runs share one group per ref, where a newer
// push cancels the older run.
func TestCIRunsOnMasterAreNeverCancelled(t *testing.T) {
	t.Parallel()
	workflow := readRepoFile(t, ".github/workflows/ci.yml")
	want := "\nconcurrency:\n" +
		"  group: \"ci-${{ github.ref == 'refs/heads/master' && github.run_id || github.ref }}\"\n" +
		"  cancel-in-progress: true\n"
	if !strings.Contains(workflow, want) {
		t.Errorf("ci.yml: the concurrency is not\n%s\nA run on master must have a group of its own (its run id), so that no push cancels it; a pull request's runs share their ref's group and cancel the older one", want)
	}
	if n := strings.Count(workflow, "concurrency:"); n != 1 {
		t.Errorf("ci.yml: %d concurrency blocks; the one at the top is the only one, so that no job sets a group of its own that cancels a run on master", n)
	}
}
