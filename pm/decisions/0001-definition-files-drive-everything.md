# 0001. MODFLOW 6 definition files drive every package

Date: 2026-12-22
Status: accepted

## Context

FloPy is about 176,000 lines of Python. 75,000 of them are MODFLOW 6 support, and its 104
package classes are generated from the MODFLOW 6 definition (.dfn) files (109 generated
modules, counting the 4 model classes and the simulation). Porting those
classes by hand would copy FloPy's size and fall behind every MODFLOW 6 release.

## Decision

flors embeds the 130 definition files that ship with MODFLOW 6 (6.8.2 today) and uses one
generic writer for all of them. A variable is checked against its definition (name, kind,
record membership) when it is set, and blocks are written in definition-file order.

flors covers MODFLOW 6 only. MODFLOW-2005, MODFLOW-USG, MT3D, SEAWAT and plotting are out
of scope.

## Consequences

- Every MODFLOW 6 component can be written today. When this was decided, only the lesson 2
  model (DIS, NPF, IC, CHD, WEL, RCHA, OC, IMS, TDIS) had been run and matched against FloPy.
  Update, 22 Dec 2026: all 113 official MODFLOW 6 examples now load, write and run through
  flors with outputs equal to FloPy's and to the original run bit for bit
  (`bench/README.md`). `pm/parity.md` lists which package types those runs cover.
- A new MODFLOW 6 release is picked up by replacing the `dfn` folder and rerunning the tests.
- Name checks happen when the program runs, not when it compiles. Generated typed structs
  per package would move them to compile time; nothing does that yet.
