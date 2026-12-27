//go:build darwin || linux

package hook

import (
	"net"
	"os"
	"testing"
)

func TestCodexFooterSocketPeer(t *testing.T) {
	t.Parallel()
	// Let the OS pick a short name even when TempDir is a long macOS path.
	dir, err := os.MkdirTemp("/tmp", "brigade-peer-") //nolint:usetesting // sun_path length, see above
	if err != nil {
		t.Fatal(err)
	}
	defer os.Remove(dir)
	path := dir + "/daemon"
	var lc net.ListenConfig
	l, err := lc.Listen(t.Context(), "unix", path)
	if err != nil {
		t.Fatal(err)
	}
	defer l.Close()
	c, err := dialCodex(t.Context(), path, os.Getpid())
	if err != nil {
		t.Fatal(err)
	}
	_ = c.Close()
	if c, err = dialCodex(t.Context(), path, os.Getppid()); err == nil || c != nil {
		t.Fatal("accepted a different peer")
	}
}
