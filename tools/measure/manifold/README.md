# Verdicts near the tolerance

`near.mjs` is the round-5 review's script (R5.15) with the two builds as
arguments. It takes 10,000 points exactly on the circle of radius `1e-10`
— the default tolerance — in the (scalar, e12) plane, which a pure vector
forbids, and counts how many have a different distance and a different
verdict between the two builds.

`recorded/`: `649b002` against `c28599c`. The distance differs on 4,749;
the verdict flips on 4,129 — 3,561 from fail to pass, 568 from pass to
fail. The shared implementation decides by a distance computed one way
(fused arithmetic, then without under- or overflow: review round 5,
R5.8); a verdict within a rounding of the tolerance moves with it.
