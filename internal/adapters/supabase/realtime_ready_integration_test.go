//go:build !windows

package supabase

import (
	"context"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"sync"
	"testing"
	"time"
)

// Realtime's partitions of realtime.messages, held before the first live
// test (work item 448). A private channel's join is authorised by a query
// on realtime.messages, which is partitioned by day: with no partition for
// today, Realtime refuses every join with "MissingPartition: Realtime was
// unable to find the expected messages partition", and whichever live test
// joins first fails on that, far from its cause. Realtime makes the
// partitions from yesterday to three days ahead when it starts; a local
// stack left running for longer than that had none for today (2026-12-13,
// after the lanes had stood down since 25 November), and CI's fresh stack
// has a few seconds after Realtime is healthy before they are made. So the
// first live test asks for today's and tomorrow's partitions, restarts
// Realtime once when one is missing, as the fault tests restart it, and
// waits for them under the hang catcher; it fails with the cause and what
// was tried only when they are still missing after that.

// dbContainer is the local stack's Postgres container, named as
// realtimeContainer is.
const dbContainer = "supabase_db_brigade"

// realtimePartitions is the one check of a test binary: its finding, said
// in the first live test, and a failure every live test repeats.
var realtimePartitions struct {
	once sync.Once
	note string
	fail string
}

// requireRealtimePartitions is liveRig's: the check runs once, in the
// first live test, and its failure fails every live test after it.
func requireRealtimePartitions(t *testing.T) {
	t.Helper()
	realtimePartitions.once.Do(func() {
		realtimePartitions.note, realtimePartitions.fail = ensureRealtimePartitions(t)
		if realtimePartitions.note != "" {
			t.Log(realtimePartitions.note)
		}
	})
	if realtimePartitions.fail != "" {
		t.Fatal(realtimePartitions.fail)
	}
}

// ensureRealtimePartitions asks for today's and tomorrow's partitions
// (UTC, as Realtime names them), restarts Realtime once when one is
// missing and waits for them. note is what the first test logs; fail is
// set only when they are still missing after the restart. Without docker
// access the rig cannot ask, says so, and goes on.
func ensureRealtimePartitions(t *testing.T) (note, fail string) {
	t.Helper()
	if os.Getenv("BRIGADE_TEST_DOCKER") == "" {
		return "BRIGADE_TEST_DOCKER unset: the rig cannot ask whether Realtime has today's partition of realtime.messages, and goes on", ""
	}
	if _, err := exec.LookPath("docker"); err != nil {
		return "docker is not on PATH: the rig cannot ask whether Realtime has today's partition of realtime.messages, and goes on", ""
	}
	now := time.Now().UTC()
	want := []string{partitionName(now), partitionName(now.AddDate(0, 0, 1))}
	missing, err := missingPartitions(t, want)
	if err != nil {
		return "the rig could not ask the database for Realtime's partitions, and goes on: " + err.Error(), ""
	}
	if len(missing) == 0 {
		return "", ""
	}
	if out, err := dockerRun(t, "restart", realtimeContainer); err != nil {
		return "", fmt.Sprintf("Realtime has no partition %s of realtime.messages, and `docker restart %s` failed: %v\n%s", strings.Join(missing, ", "), realtimeContainer, err, out)
	}
	// Realtime makes the partitions while it starts, which can be before it
	// takes connections: the rig waits for both, the partitions and the
	// container's own health check (Realtime's /api/ping, which a restart
	// sets back to "starting"), so the first test does not dial a Realtime
	// that is still starting.
	restarted := time.Now()
	for {
		got, err := missingPartitions(t, want)
		healthy := realtimeHealthy(t)
		if err == nil && len(got) == 0 && healthy {
			return fmt.Sprintf("Realtime had no partition %s of realtime.messages (it makes them from yesterday to three days ahead when it starts, so a Realtime left running longer has none for today): the rig restarted it, and it had them and answered its health check %s later",
				strings.Join(missing, ", "), time.Since(restarted).Round(time.Second)), ""
		}
		if time.Since(restarted) > hangCatcher {
			return "", fmt.Sprintf("Realtime had no partition %s of realtime.messages, and %s after `docker restart %s` the partitions still missing are %v (ask error: %v) and its health check passes: %v. Every private channel's join is refused with MissingPartition while one is missing",
				strings.Join(missing, ", "), hangCatcher, realtimeContainer, got, err, healthy)
		}
		time.Sleep(500 * time.Millisecond)
	}
}

// realtimeHealthy reports whether the Realtime container's own health
// check passes.
func realtimeHealthy(t *testing.T) bool {
	t.Helper()
	out, err := dockerRun(t, "inspect", realtimeContainer)
	return err == nil && strings.Contains(out, `"Status": "healthy"`)
}

// partitionName is Realtime's name for the day's partition of
// realtime.messages.
func partitionName(day time.Time) string {
	return "messages_" + day.Format("2006_01_02")
}

// missingPartitions is those of names that realtime.messages has no
// partition for, asked of the database over docker exec.
func missingPartitions(t *testing.T, names []string) ([]string, error) {
	t.Helper()
	quoted := make([]string, len(names))
	for i, n := range names {
		quoted[i] = "'" + n + "'"
	}
	query := "select n from unnest(array[" + strings.Join(quoted, ",") + "]) as n where to_regclass('realtime.' || n) is null order by n"
	ctx, cancel := context.WithTimeout(context.WithoutCancel(t.Context()), 90*time.Second)
	defer cancel()
	//nolint:gosec // G204: argv array, no shell; the container is a constant and the names are this file's own
	out, err := exec.CommandContext(ctx, "docker", "exec", dbContainer, "psql", "-U", "postgres", "-At", "-c", query).CombinedOutput()
	if err != nil {
		return nil, fmt.Errorf("docker exec %s psql: %w: %s", dbContainer, err, strings.TrimSpace(string(out)))
	}
	return strings.Fields(string(out)), nil
}
