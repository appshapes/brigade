//go:build darwin || linux

package hook

import (
	"context"
	"net"
	"os"
)

func dialCodex(ctx context.Context, path string, pid int) (net.Conn, error) {
	var d net.Dialer
	c, err := d.DialContext(ctx, "unix", path)
	if err != nil {
		return nil, err
	}
	u, ok := c.(*net.UnixConn)
	if ok {
		raw, e := u.SyscallConn()
		matched := false
		if e == nil && raw.Control(func(fd uintptr) { matched = codexPeer(fd, pid) }) == nil && matched {
			return c, nil
		}
	}
	_ = c.Close()
	return nil, os.ErrPermission
}
