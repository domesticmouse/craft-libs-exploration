# Interactive Circuit Capture

An interactive, agent-assisted desktop environment for designing electronic circuits and reviewing schematics prior to KiCad PCB layout.

## Language

**Circuit**:
The complete electronic design being captured, composed of **Functional Blocks**, **Components**, and **Nets**.
_Avoid_: Project, board, design

**Functional Block**:
A named logical grouping of **Components** and **Nets** representing a stage or reusable subcircuit within a **Circuit** (such as an input preamp or full-wave rectifier).
_Avoid_: Module, sheet, group

**Component**:
A single physical electronic part in a **Circuit**, identified by a reference designator (such as `R1` or `U1`) and carrying **BOM Metadata**.
_Avoid_: Part, device, element

**Unit**:
One independent electrical section of a multi-unit **Component** (such as one op-amp inside a quad `TL074`) that can be placed independently on a **Schematic**.
_Avoid_: Gate, section, sub-part

**Pin**:
A numbered or named electrical terminal on a **Component** or **Unit** that connects to a **Net**.
_Avoid_: Port, pad, lead

**Net**:
A named electrical connection tying together **Pins** across a **Circuit**, including power rails such as `+12V`, `-12V`, and `GND`.
_Avoid_: Wire, trace, signal

**Schematic**:
The human-readable 2D diagram of a **Circuit**, showing **Component** and **Unit** symbols, routed wires for **Nets**, and **Schematic Labels**.
_Avoid_: Diagram, blueprint

**Schematic Label**:
Text placed on a **Schematic** for human readability—such as reference designators, values, or net names—distinct from physical PCB silkscreen.
_Avoid_: Silkscreen, annotation

**ERC**:
Electrical Rules Check: validation of a **Circuit**'s connectivity and metadata, such as unconnected **Pins**, missing footprints, or power-pin conflicts.

**BOM Metadata**:
Sourcing and manufacturing attributes attached to a **Component** (such as footprint, LCSC or Tayda part number, MPN, DNP status, and downstream silkscreen label).
_Avoid_: Fields, properties

**Review Pin**:
A positioned audit marker or note attached to a **Component**, **Pin**, **Net**, or coordinate on a **Schematic** for interactive human-and-agent review.
_Avoid_: Sticky note, comment

**KiCad Handoff**:
The exported netlist, schematic, and bill-of-materials artifacts that pass a verified **Circuit** downstream to KiCad PCB layout and manufacturing.
_Avoid_: Build output, fab pack
