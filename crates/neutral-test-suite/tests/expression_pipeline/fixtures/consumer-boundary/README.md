# Registered consumer boundary facts

The two JSON files preserve the exact reviewed bytes from
`portable/specs/fixtures/consumer/boundary.json` and
`portable/conformance/oracles/consumer/boundary.json`. The test pins their
original SHA-256 digests and checks the complete case-ID correspondence.

The embedded source is captured and compiled under the current /3 profile;
entry cases exercise independently decoded artifacts through the standalone
probe. The public origin cases compare only the facts exposed by the current
reader, plus the retained private-reuse occurrence on the complete artifact.

The old /2 compatibility and malformed-artifact records are historical facts,
not current encoded fixtures. The general standalone member-selector envelope
and full public attribution remain separate requirements. No historical
profile is activated or oracle rewritten by these comparisons.
