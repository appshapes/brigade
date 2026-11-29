package commands

import (
	"errors"
	"runtime"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/notify"
)

// `brigade work-item page` opens the page it wrote in the member's
// default browser (work item 548, ADR 0042). The program that does it is
// the platform's own, started as an argument array and never through a
// shell, detached, with an environment built from scratch, and not waited
// for. A page that --out names is not opened, and --no-open opens none.
// A program that cannot be started is one line on stderr: the page is
// written all the same, and the command succeeds.

// The program of each platform.
const (
	// darwinOpener is macOS's own program, at its fixed place: it gives
	// the file to the application that opens HTML files.
	darwinOpener = "/usr/bin/open"
	// linuxOpener is the desktop's program, found on PATH.
	linuxOpener = "xdg-open"
	// windowsOpener is under SystemRoot, and windowsOpenerEntry the
	// function of url.dll that opens an address with its own program.
	// `cmd /c start` would do the same through a shell.
	windowsOpener      = `\System32\rundll32.exe`
	windowsOpenerEntry = "url.dll,FileProtocolHandler"
)

// The reasons pageOpener gives for a machine that cannot open a page:
// fixed text, safe on a line of stderr.
const (
	WhyNoOpenerLinux   = linuxOpener + " is not on PATH"
	WhyNoOpenerWindows = "SystemRoot does not name a directory on a drive, so rundll32.exe cannot be found"
	WhyNoOpenerOS      = "no program that opens a page is known for this system"
)

// WorkItemPageNotOpened starts the one line on stderr for a page that was
// written and could not be opened; the reason follows it.
const WorkItemPageNotOpened = "brigade: work-item page wrote the page and did not open it in a browser: "

// pageOpener is the argument array that opens the page on this kind of
// machine, or nil and the reason there is none. goos is runtime.GOOS;
// path is the page's file and address the same as a file: URL; getenv
// reads the caller's environment and lookPath searches its PATH. Nothing
// here runs a program, so each platform's form is held by a test on
// every platform.
//
// macOS takes the path. Linux and Windows take the address: xdg-open
// wants a URL, and rundll32 gives the rest of its command line to the
// function as it is, so a path with a space, which Go would put in
// quotes, would not open. The address has no space: fileURL escapes it.
func pageOpener(goos, path, address string, getenv func(name string) string, lookPath func(name string) (string, bool)) ([]string, string) {
	switch goos {
	case "darwin":
		return []string{darwinOpener, path}, ""
	case "linux":
		p, ok := lookPath(linuxOpener)
		if !ok {
			return nil, WhyNoOpenerLinux
		}
		return []string{p, address}, ""
	case "windows":
		root := strings.TrimRight(getenv("SystemRoot"), `\/`)
		if !onADrive(root) {
			return nil, WhyNoOpenerWindows
		}
		return []string{root + windowsOpener, windowsOpenerEntry, address}, ""
	default:
		return nil, WhyNoOpenerOS
	}
}

// onADrive reports whether a Windows path, with no separator at its
// end, begins with a drive: `C:` or `C:\Windows`. A relative SystemRoot
// would find rundll32.exe from the directory the command runs in, which
// is the project's: a program is never started from there (the rule of
// notify.LookPath for a relative entry of PATH). It reads the text only,
// so every platform's tests hold it.
func onADrive(root string) bool {
	if len(root) < 2 || root[1] != ':' {
		return false
	}
	if c := root[0]; (c < 'A' || c > 'Z') && (c < 'a' || c > 'z') {
		return false
	}
	return len(root) == 2 || root[2] == '\\' || root[2] == '/'
}

// pageOpenerEnvNames is what the program that opens a page gets from the
// caller's environment beside adapterkit.ChildEnv's allow-list (PATH,
// HOME, the temporary directory, the language, XDG_*, the proxies, and on
// Windows the system's and the profile's directories). On Linux and on
// Windows a browser that is not running yet starts as a child of that
// program and has this environment too. Each name is here for a reason,
// and everything else stays out: the session's messaging token, every
// BRIGADE_* variable and every key of another tool.
var pageOpenerEnvNames = []string{
	// Linux: the display the browser's window goes to, on X11 and on
	// Wayland, and the file that lets a program use an X11 display.
	"DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY",
	// Linux: the session bus, on which xdg-open asks the desktop for the
	// default browser and a browser that runs takes the address. Only a
	// value that names sockets is kept (dbusAddressIsSockets).
	dbusSessionBusAddress,
	// Linux: the names by which xdg-open tells which desktop this is,
	// beside XDG_CURRENT_DESKTOP, which ChildEnv keeps.
	"DESKTOP_SESSION", "KDE_FULL_SESSION", "KDE_SESSION_VERSION", "GNOME_DESKTOP_SESSION_ID",
	// Linux under Windows (WSL): what its xdg-open needs to start the
	// browser of Windows.
	"WSL_DISTRO_NAME", "WSL_INTEROP",
	// Windows: where the browsers are installed, and whose profile the
	// browser opens.
	"ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData", "ALLUSERSPROFILE", "PUBLIC", "USERNAME", "USERDOMAIN",
}

// dbusSessionBusAddress is the variable that says where the session bus
// is.
const dbusSessionBusAddress = "DBUS_SESSION_BUS_ADDRESS"

// dbusAddressIsSockets reports whether every address in a D-Bus address
// list is a Unix socket, the form a desktop's session bus has. D-Bus
// has other transports, and one of them, `unixexec:`, starts the program
// that the address names when a client connects. So a value with any
// other transport is not given to the program that opens a page: a
// variable alone must never choose a program to run. Without the
// variable, xdg-open still opens the page on most desktops, and where it
// cannot, the member opens the address the command printed.
func dbusAddressIsSockets(value string) bool {
	for _, address := range strings.Split(value, ";") {
		if !strings.HasPrefix(address, "unix:") {
			return false
		}
	}
	return true
}

// pageOpenerEnv is the whole environment of the program that opens a
// page, built from scratch: ChildEnv's allow-list of environ, then the
// names above that environ sets.
func pageOpenerEnv(environ []string) []string {
	extra := make([]string, 0, len(pageOpenerEnvNames))
	for _, name := range pageOpenerEnvNames {
		value := adapterkit.Getenv(environ, name)
		if value == "" || (name == dbusSessionBusAddress && !dbusAddressIsSockets(value)) {
			continue
		}
		extra = append(extra, name+"="+value)
	}
	return adapterkit.ChildEnv(environ, extra...)
}

// startPageOpener starts the platform's program on the page and does not
// wait for it. A nil error says that the program started: what the
// browser did after that, the command does not know.
func startPageOpener(path string, environ []string) error {
	pathVar := adapterkit.Getenv(environ, "PATH")
	argv, why := pageOpener(runtime.GOOS, path, fileURL(path),
		func(name string) string { return adapterkit.Getenv(environ, name) },
		func(name string) (string, bool) { return notify.LookPath(pathVar, name) })
	if argv == nil {
		return errors.New(why)
	}
	return adapterkit.StartDetached(adapterkit.QuietSpec{Argv: argv, Env: pageOpenerEnv(environ)})
}

// openPage is the opener of an invocation whose Deps name none. It is a
// variable so that the package's tests replace it for every test at once
// (TestMain): no test may start a browser on the developer's machine.
var openPage = startPageOpener

// openPage gives the page to the member's browser through the seam.
func (inv Invocation) openPage(path string) error {
	if inv.Deps.OpenPage != nil {
		return inv.Deps.OpenPage(path)
	}
	return openPage(path, inv.Environ)
}
