package hook

import "golang.org/x/sys/unix"

func codexPeer(fd uintptr, pid int) bool {
	peer, err := unix.GetsockoptUcred(int(fd), unix.SOL_SOCKET, unix.SO_PEERCRED)
	return err == nil && int(peer.Pid) == pid
}
