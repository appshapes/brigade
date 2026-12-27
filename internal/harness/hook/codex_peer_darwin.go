package hook

import "golang.org/x/sys/unix"

func codexPeer(fd uintptr, pid int) bool {
	peer, err := unix.GetsockoptInt(int(fd), unix.SOL_LOCAL, unix.LOCAL_PEERPID)
	return err == nil && peer == pid
}
