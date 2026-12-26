<!-- SPDX-License-Identifier: Apache-2.0 -->

# Standalone probe tests

The expression tests construct current `/3` artifacts without linking the
compiler into the probe executable. They check public root selection,
redaction, current identities, bounded rendering, cancellation, allocation
failure, and rejection of historical or unknown artifact magic. The command
tests keep help, version, and argument handling stable.

## Reader-only consumer

Run `cargo test -p neutral-probe --test expression` with the encoded fixtures in
this directory. The probe selects the public plan, enumerates operations, follows
the result selector through the embedded vocabulary and checks the Boolean guard.
The false branch retains the prepare prerequisite and computes 0.125 without the
producer output. No backend operation runs.

The [producer parity tests](../../neutral-test-suite/tests/expression_pipeline/consumer/generations.rs)
compare both files byte for byte against fresh encodings. Regenerate
`consumer.bin` from `consumer.neu` and `consumer-domain.json`, and
`restrictions.bin` from `deferred-restrictions.neu` and `registered/bundle.json`
when intentionally changing those fixtures. The standalone tests read only
these artifacts.
