/// Canonical ~15-component `EnvelopeFollowerWithSkewLimiter` fixture in declarative `.ckt` format.
///
/// Includes:
/// - Input jack `J1` (WQP-PJ398SM) and output jack `J2`
/// - Quad op-amp `TL074` split into 4 independent units (`U1A`..`U1D`)
/// - Dual Schottky rectifier `D1` (`BAT54S`)
/// - Passives (`R1`..`R8`, `C1`..`C3`, `RV1`) with footprint, LCSC, and silkscreen metadata
/// - `+12V`, `-12V`, and `GND` rails
/// - Two intentional ERC faults:
///   1. `R8` has an empty footprint (`fp=""`)
///   2. `U1D.+` is unconnected (floating non-inverting op-amp input)
pub const DEFAULT_CKT_SOURCE: &str = r#"# EnvelopeFollowerWithSkewLimiter — Declarative Circuit-as-Code Prototype
# Edit this file externally (or from Agy / code-cli) to see live FSEvents reload!
circuit "EnvelopeFollowerWithSkewLimiter" rev "0.3-proto"

# Functional Blocks (schematic layout regions)
block "Input Stage"          @rect(40, 50, 300, 320)
block "Full-Wave Rectifier"  @rect(370, 50, 320, 320)
block "Skew Limiter"         @rect(720, 50, 320, 320)
block "Output Buffer"        @rect(1070, 50, 300, 320)

# Input Stage
part J1   "WQP-PJ398SM"  block="Input Stage"         fp="Connector_Audio:Jack_3.5mm_QingPu_WQP-PJ398SM" lcsc="C5142758" silk="IN"   @pos(110, 175)
part C1   "1uF"          block="Input Stage"         fp="Capacitor_SMD:C_0603_1608Metric"                lcsc="C15849"   silk="C1"   @pos(195, 160)
part R1   "100k"         block="Input Stage"         fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C25803"   silk="R1"   @pos(195, 255)
unit U1A  "TL074"        block="Input Stage"         fp="Package_SO:SOIC-14_3.9x8.7mm_P1.27mm"           lcsc="C7476"    silk="U1"   @pos(275, 185)

# Full-Wave Rectifier
part R2   "10k"          block="Full-Wave Rectifier" fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C25804"   silk="R2"   @pos(430, 145)
part R3   "10k"          block="Full-Wave Rectifier" fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C25804"   silk="R3"   @pos(430, 240)
unit U1B  "TL074"        block="Full-Wave Rectifier" fp="Package_SO:SOIC-14_3.9x8.7mm_P1.27mm"           lcsc="C7476"    silk="U1"   @pos(535, 185)
part D1   "BAT54S"       block="Full-Wave Rectifier" fp="Package_TO_SOT_SMD:SOT-23"                      lcsc="C37704"   silk="D1"   @pos(630, 185)

# Skew Limiter (Attack / Release Slew)
part R4   "4.7k"         block="Skew Limiter"        fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C23162"   silk="R4"   @pos(785, 145)
part RV1  "B100k"        block="Skew Limiter"        fp="Potentiometer_THT:Potentiometer_Alpha_RD901F"   lcsc="C2918211" silk="SKEW" @pos(875, 165)
part C2   "100nF"        block="Skew Limiter"        fp="Capacitor_SMD:C_0603_1608Metric"                lcsc="C14663"   silk="C2"   @pos(875, 275)
unit U1C  "TL074"        block="Skew Limiter"        fp="Package_SO:SOIC-14_3.9x8.7mm_P1.27mm"           lcsc="C7476"    silk="U1"   @pos(975, 195)

# Output Buffer & Rail Decoupling
part R5   "1k"           block="Output Buffer"       fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C21190"   silk="R5"   @pos(1135, 165)
part R6   "100k"         block="Output Buffer"       fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C25803"   silk="R6"   @pos(1135, 250)
part R7   "2.2k"         block="Output Buffer"       fp="Resistor_SMD:R_0603_1608Metric"                 lcsc="C4190"    silk="R7"   @pos(1225, 295)
part R8   "10k"          block="Output Buffer"       fp=""                                              lcsc="C25804"   silk="R8"   @pos(1225, 110)
part C3   "100nF"        block="Output Buffer"       fp="Capacitor_SMD:C_0603_1608Metric"                lcsc="C14663"   silk="C3"   @pos(1135, 320)
unit U1D  "TL074"        block="Output Buffer"       fp="Package_SO:SOIC-14_3.9x8.7mm_P1.27mm"           lcsc="C7476"    silk="U1"   @pos(1215, 200)
part J2   "WQP-PJ398SM"  block="Output Buffer"       fp="Connector_Audio:Jack_3.5mm_QingPu_WQP-PJ398SM" lcsc="C5142758" silk="ENV"  @pos(1310, 200)

# Signal Nets
net IN_JACK   J1.T   -> C1.1
net IN_AC     C1.2   -> R1.1   -> U1A.+
net IN_BUF    U1A.OUT -> U1A.- -> R2.1
net RECT_SUM  R2.2   -> R3.1   -> U1B.-
net RECT_DRV  U1B.OUT -> D1.1  -> D1.2
net RECT_OUT  D1.3   -> R4.1
net SKEW_IN   R4.2   -> RV1.1
net SKEW_CAP  RV1.2  -> C2.1   -> U1C.+
net SKEW_OUT  U1C.OUT -> U1C.- -> R5.1
net OUT_NODE  R5.2   -> R6.1   -> R8.1 -> U1D.-
net ENV_OUT   U1D.OUT -> R7.1  -> J2.T

# Power Rails (+12V / -12V / GND)
rail +12V     R8.2   -> C3.1
rail -12V     RV1.3
rail GND      J1.S   -> J1.TN  -> R1.2 -> U1B.+ -> R3.2 -> C2.2 -> R6.2 -> R7.2 -> C3.2 -> J2.S -> J2.TN
"#;
