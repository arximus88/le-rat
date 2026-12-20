# jobs

Background jobs and scheduled tasks in plain Rust: a pool of worker threads with retries, and cron times in a time zone. Tracking: [#284](https://github.com/openrattleorg/rattle/issues/284).

| Module | What | Notes |
|---|---|---|
| `queue` | `Queue`, `Job`, `Failed` | `Queue::new(workers)`; `push`, `wait_idle`, `done`, `take_failed`, `shutdown` |
| `cron` | `Cron`, `CronError` | `Cron::parse("*/15 9-17 * * mon-fri")`; `next_after(t, &zone)`; `matches(date, hour, minute)` |
| `schedule` | `Scheduler`, `Running`, `system_clock` | `add(cron, now, make_job)`; `due(now)` gives the jobs due; `spawn(queue, clock)` runs it on a thread |

```rust
let queue = Arc::new(Queue::new(4));
queue.push(Job::new("send welcome mail", move |_try| send(&to)).tries(5).backoff(Duration::from_secs(2))).ok(); // Err(job) only after shutdown

let mut scheduler = Scheduler::new(Zone::tzif(&std::fs::read("/usr/share/zoneinfo/Europe/Paris")?)?);
scheduler.add(Cron::parse("0 3 * * *")?, system_clock(), || Job::new("nightly report", |_| report()));
let running = scheduler.spawn(Arc::clone(&queue), system_clock);
```

## Jobs

A job is a name and a function given its try number (1 for the first). An `Err` or a panic is a failure: with tries left, the job waits `backoff`, then twice that, four times, and so on (at most a day), and runs again; with none left, it goes to `take_failed` with the error of every try. A panic leaves the worker alive and reads `panicked: <message>`. Ready jobs run in the order they became ready.

`shutdown` stops taking jobs (a `push` after it gives the job back), lets the running jobs finish, joins the workers and returns the names of the jobs that had not started or were waiting for their next try. Dropping the queue does the same.

## Cron times

Five fields, `minute hour day month weekday`, as in most Unix crons: `*`, `5`, `1-5`, `*/15`, `1-30/2`, `5/20` (5 to the end, every 20), lists joined by commas, three-letter English names for months and weekdays, and Sunday as 0 or 7. When both the day of the month and the weekday are given (neither starts with `*`), either one matching is enough. `@yearly`, `@monthly`, `@weekly`, `@daily` and `@hourly` stand for their five fields. A time that no date has (`0 0 30 2 *`) is refused.

Times are wall-clock times in the scheduler's zone (see [`datetime`](../datetime/README.md)). When the clocks go forward past a time, it does not run that day; when they go back over it, it runs the first time only.

## Scheduling

`due(now)` returns the job of each task whose time has come, in the order the tasks were added, and moves each to its first time after `now`. A task asleep past several of its times (the machine slept) runs once, not once per missed time. The thread from `spawn` reads its clock every second; `Running::stop` (or dropping it) stops it.

## What it does not do

- **Keep jobs across restarts** or share one queue between machines: the queue lives in memory. A database is the place for a durable queue.
- **Async jobs**: a job is a plain function on a worker thread.
- **Seconds or years** in cron times, and `@reboot`.

## Tests

`stack/test.sh jobs`. They check cron times against fixed answers and against a minute-by-minute scan across both clock changes of a year in New York, a zone changing at 00:30 and one half an hour off, refused times; a queue of 50 jobs on 3 workers with a job that fails three times and its doubling waits, one that fails every try and once panics, shutdown with a job running, jobs waiting and one waiting for a retry; and a scheduler, by `due` and on its thread with a clock the test moves.
