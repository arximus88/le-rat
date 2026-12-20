# A bill, split to the kopeck

`bill 1000.00 3` says what each of three friends pays. 1000.00 doesn't divide by 3, so someone has to pay a kopeck more. The library [`split`](split) decides who, and is proved to keep three promises for every bill below 2^64 kopecks and every number of people from 1 up.

| Clause of [`share`](split/src/lib.rt) | What it promises |
|---|---|
| `nothing_lost` | All the parts add up to the bill exactly. |
| `fair` | Nobody pays over a kopeck more than anybody else. |
| `amount` | It returns the part that [the specification](split/specs/Lib.antt) gives. |

It is also `#[total]`, so it always ends and never panics, divides by zero or overflows. [The proof](split/proofs/Lib.antt) is about forty lines.

[`main`](src/main.rt) is in the Rust dialect with no contract. It is proved safe, and that it only calls `share` with at least one person. Nothing proves that it reads its arguments or prints the parts correctly.

## On Linux

Build the compiler first, as [the README](../../README.md#building-from-source) says. Then, from the `rattle` folder:

```sh
bazel run //examples/bill -- 1000.00 3
bazel test //examples/bill:all
```

## On Windows

The scripts in [`windows`](../../../windows/README.md) do it without WSL or Bazel. From the top of the repository:

```powershell
python -X utf8 -B windows\native\prove.py --std rattle\examples\bill\split rattle\examples\bill
python -X utf8 -B windows\native\tests\test_bill.py rattle\build\stage5\rattle.exe rattle\build\stage5 windows\native\build\proof-check
```

The first proves the program. The second breaks the library in four ways, such as losing the remainder, and requires that each is refused. The theorem is about the program on Linux, so it doesn't cover the `.exe`.
