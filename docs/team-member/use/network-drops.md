# Ride out a network drop

Nothing to do. Your session keeps trying to reconnect for as long as it runs.

- At first it tries again every few seconds; after ten failures in five minutes it tries at least every 5 minutes.
- It also tries when your session is next active: when you type, or when a turn ends.
- Messages sent to your session meanwhile wait on the server and arrive when it reconnects. Teammates see your
  session as `offline` until then.

A command that sends or changes something waits for a network that is silent: it begins another connection to the Brigade server each 5 seconds
and takes the first that comes, for up to 17 seconds. What a failure says tells you where to look:

| The failure says | What it means |
| --- | --- |
| `could not reach the server: no connection in 17 s` | Nothing came back from the server's address, and the request was not sent. Your network, or the server is down. |
| `could not reach the server: it was connected, and the secure connection did not come about in 17 s` | The same, a step further on the way. |
| `the server was reached and did not answer in time` | There was a connection, and the request had no answer. The server may have it and may have done what was asked: look before you run the command again. |

At your next prompt you see one line:

```
Brigade: this session is not receiving team messages (unavailable). Brigade tries again at least every 5 minutes. Messages wait on the server until it reconnects.
```

Once it has been reconnected for a minute, one more:

```
Brigade: this session is receiving team messages again, after about 17 minutes without.
```

A failure that trying again cannot fix still stops the watcher, and the line says what to do; a revoked
membership says ``run `brigade team join` again``. Brigade keeps one line per subject at a prompt, its newest, so
you may see several `Brigade` lines at once (the folder sync line is another).

In Claude Code nothing is lost either when many messages come during one long turn, or when the session is killed while
some wait: Brigade counts a message as arrived only once the session's own record shows that the model has it, and
hands over again what was dropped
([docs/security.md, section 4](../../security.md#4-every-session-receives-including-unattended-ones)).
