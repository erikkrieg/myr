{ today }:
let
  advisory = "RUSTSEC-2026-0543";
  expires = "2027-02-01";
  policy = builtins.fromTOML (builtins.readFile ../deny.toml);
  expired = day: exceptions:
    day >= expires && builtins.any (entry: (entry.id or entry) == advisory) exceptions;
in
assert !(expired "2027-01-31" [ advisory ]);
assert expired expires [ { id = advisory; } ];
assert expired expires [ advisory ];
assert !(expired expires [ ]);
if expired today (policy.advisories.ignore or [ ]) then
  throw "${advisory} exception expired on ${expires} UTC. See docs/dependencies.md."
else
  true
