# mitcad-pipe-flow

What flows through pipework, from the flow data of its components
(mitcad#7193): a reader of evaluated flow blocks and a small reference
calculation that proves the format holds what a calculation needs. The format
is in [docs/libraries.md](../../docs/libraries.md), *Flow data*. No OCCT, no
kernel, no model types, no command and no texts for users; the later
calculation starts from here. (`core/flow` is the airflow solver.)

```rust
let mut net = Network::new(Fluid::Water.at(20.0)?);
let pump = net.add("pump", &pump_block, State::at_setting("2"));   // the flow_data query's `evaluated`
let valve = net.add("valve", &valve_block, State::at_position("opening", 0.4));
net.join((pump, "outlet"), (valve, "a"));
net.join((valve, "b"), (pump, "inlet"));
let answer = net.solve()?;
answer.flow(valve, "main");          // m³/h
answer.duty(pump, "main");           // rise, head, power, NPSH
```

| Part | Source | File |
|---|---|---|
| The evaluated block; what is unknown is not calculated | the format | `block.rs` |
| Curves monotone between their points | Fritsch and Carlson, SIAM J. Numer. Anal. 17 (1980) | `curve.rs` |
| Pipe friction | Darcy and Weisbach; 64/Re; Colebrook and White | `laws.rs` |
| Bends, expansions, contractions without a coefficient | Weisbach; Borda and Carnot; Crane TP 410 for cones | `laws.rs` |
| Pumps: constant and proportional pressure, set speed | the format; the affinity laws | `laws.rs` |
| Tees without measured coefficients | Crane TP 410 (2009) | `tee.rs` |
| Water, air, propylene glycol by its share | IAPWS; Cengel, table A-15; Melinder (2010) | `fluid.rs` |
| The network: Newton's method, one-way paths | | `network.rs` |

It refuses to give a number where data are missing or not known and names the
path (`Refusal`). A flow beyond a maker's last point is in `Answer::outside`;
what was worked out by a formula, or measured with another fluid, is in
`Answer::notes`.

`tests/pipe_flow/cases.rs` has the format's ten cases, each with how its value
was found.
