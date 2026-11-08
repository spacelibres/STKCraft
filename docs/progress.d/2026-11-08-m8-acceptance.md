# 2026-11-08 — M8 验收（CCSDS/SPICE）

- **CCSDS：** NDM KVN 全族 OPM/OMM/OEM/ADM(AEM/ACM/APM)/TDM/CDM/RDM/PRM；NDM/XML OPM/OMM/TDM/CDM/AEM/APM/ACM/PRM；严格 XML、错误路径、未知字段保留、大小/深度上限；formats 37 测试。
- **SPICE：** DAF、SPK 2/3/9/13、二进制 PCK type2/3、CK type2/3、LSK/FK/meta-kernel、SCLK tick↔ET；真实 de440s.bsp 与 moon_pa_de440_200625.bpc ignored smoke 通过；ephem 17+2 ignored。
- **集成：** engine kernel.load/list/state/orientation、CLI kernel、UI 内核面板；真实 de440s state 修复。
- **边界：** 真实 CK/SCLK 文件未验证、XML 未覆盖全部可选块、PCK type20/DSK 未做。
- **门：** cargo xtask ci 通过。
