//! Theme for the read-only mission timeline. One shared ruler and rail.
pub const STYLE: &str = r#"
*{box-sizing:border-box}
body{margin:0}
#app{
 --blue:#007bff;--red:#ff3733;--sun:#f4f764;--night:#0d1721;
 --ink:#122a44;--muted:#586979;--muted-night:#afbfce;--rule:#c9d0d8;--surface:#f1f5f9;--card:#fcfdfe;
 --primary:#006ce0;--success:#176e55;--warn:#845a0b;--danger:#c01c34;--rail:272px;
 min-height:100vh;background:var(--surface);color:var(--ink);padding-bottom:32px;
 font:14px/1.5 Arial,"Microsoft YaHei",sans-serif;font-variant-numeric:tabular-nums;
}
#app.dark{color-scheme:dark;--ink:#f1f5f9;--muted:#afbfce;--card:#162638;--rule:#34465b;--surface:#09131e;--primary:#66b1ff;--success:#70dabb;--warn:#f4f764;--danger:#ff8684}
.wrap{width:min(1440px,92%);margin:auto}
button,select{border:1px solid var(--rule);background:var(--card);color:inherit;font:inherit;border-radius:6px;padding:8px 14px;cursor:pointer;white-space:nowrap}
button:hover:not(:disabled),select:hover{border-color:var(--primary);color:var(--primary)}
button:disabled,select:disabled{opacity:.48;cursor:default}
:focus-visible{outline:3px solid #66b1ff;outline-offset:2px}
button.primary,button.primary:hover:not(:disabled){background:#006ce0;border-color:#006ce0;color:white;font-weight:bold}
button.primary:hover:not(:disabled){background:#005cbe}
header,.board{color:#fcfdfe;background:var(--night);--rule:#314456;--primary:#76bdff}
.nav,.lead,.controls,.bar,.player,.tools,.head,.track,.scrub,.totals,.subhead{display:flex;align-items:center;gap:10px}
.nav{height:56px;overflow:hidden;gap:14px}
.nav strong{font-size:22px;letter-spacing:-.6px}
.crumb{padding-left:16px;border-left:1px solid var(--rule);color:#c9d0d8}
.orbit{flex:1;height:100%;position:relative;overflow:hidden;mask-image:linear-gradient(90deg,transparent,#000 28%,#000 75%,transparent)}
.orbit:before,.orbit:after{content:"";position:absolute;inset:-76px 6%;border:1px solid #007bff9c;border-radius:50%;transform:rotate(-12deg)}
.orbit:after{transform:rotate(-8deg);border-color:#c9d0d843}
.connection{font-size:13px;color:#c9d0d8}
.connection:before{content:"";display:inline-block;width:7px;height:7px;margin-right:8px;background:currentColor;border-radius:50%}
.connected:before{background:#70dabb}
header button,.board button,.subhead button{padding:5px 11px;font-size:13px}
header button,.board button{background:transparent}
.lead,.bar{justify-content:space-between;flex-wrap:wrap}
.lead{padding:16px 0;gap:16px}
.eyebrow{font-size:13px;font-weight:bold;color:var(--primary);overflow-wrap:anywhere}
h1{font-size:24px;letter-spacing:-.8px;margin:2px 0 4px;line-height:1.35;overflow-wrap:anywhere}
.dates,.notice,.subhead small,.hash,details,dt{color:var(--muted);font-size:13px}
.dates,code,#time,td{font-family:Consolas,"Courier New",monospace}
.controls{flex-wrap:wrap;max-width:100%}
select{max-width:100%;height:40px;padding-right:26px}
.notice{margin-bottom:14px}
.notice:empty{display:none}
.notice.error{color:var(--danger)}
.board,article{border-radius:12px;overflow:hidden;box-shadow:0 3px 12px #0d17210b}
.board{padding-right:22px;--grid:#314456;--label:#afbfce}
.bar{padding:8px 0 8px 16px}
.board button{border:1px solid transparent;padding:4px 7px;min-width:28px}
.board button:hover:not(:disabled),.board .active{background:#2e455c;color:white;border-color:#65839e}
.board small,.caption{color:var(--label);font-size:12px}
.player,.tools{gap:4px}
.board .play{border-radius:50%;background:var(--blue);color:#fcfdfe}
button svg{display:block;width:18px;height:18px;pointer-events:none}
#app button:has(>svg){display:inline-grid;place-items:center;flex:none;width:32px;height:32px;min-width:0;padding:0}
#app .head button:has(>svg){width:26px;height:26px}
#app .head svg{width:16px;height:16px}
#app .controls button.primary{width:40px;height:40px}
#app button:focus-visible[aria-label]:has(>svg)::after{content:attr(aria-label);position:fixed;bottom:16px;left:16px;max-width:calc(100vw - 32px);white-space:normal;overflow-wrap:anywhere;padding:4px 8px;border-radius:4px;background:var(--night);color:#fcfdfe;border:1px solid var(--rule);z-index:5;pointer-events:none}
#time{margin:0 4px 0 10px;font-size:17px}
.tools button{border-color:var(--rule)}
.duration-fields{display:flex;justify-content:flex-end;align-items:center;gap:8px;flex-wrap:wrap;padding:0 0 10px 16px}
.duration-fields label{display:flex;align-items:center;gap:7px;color:var(--label);min-width:0}
.duration-fields input{font:14px Consolas,monospace;width:16ch;min-width:0;height:32px;padding:4px 8px;border:1px solid var(--rule);border-radius:5px;background:var(--night);color:#fcfdfe}
.duration-fields input::placeholder{color:var(--label)}
.duration-fields button{border-color:var(--rule)}
.ordinal,.gap-rule{display:flex;align-items:center;gap:5px;min-width:0}
.ordinal label,.gap-rule label{margin-left:3px}
.gap-rule input{width:18ch}
.ordinal input{width:8ch}
.duration-fields .apply,.ordinal [aria-pressed=true],.gap-rule [aria-pressed=true],.tools [aria-pressed=true]{background:#006ce0;border-color:var(--primary);color:white}
.duration-fields [role=alert]{color:var(--sun);font-size:13px}
.duration-fields input[aria-invalid=true]{border-color:var(--sun)}
.duration-value{font:14px Consolas,monospace;color:var(--primary);overflow-wrap:anywhere;max-width:calc(100% - 44px)}
.filtered-out{display:grid;place-items:center;position:absolute;inset:0;margin:auto;width:24px;height:24px;color:var(--label)}
.filtered-out svg{width:16px;height:16px}
.tools code{width:48px;text-align:center}
.tools [data-cmd=compact]{margin-right:8px}
.board.compact .row{min-height:38px}
.board.compact .clip{top:9px;bottom:9px}
.tools button:last-child{margin-left:6px}
.ruler,.row{display:grid;grid-template-columns:var(--rail) minmax(0,1fr);border-top:1px solid var(--rule)}
.head,.scrub span{padding:0 12px 0 20px;color:var(--label);font-size:12px}
.ruler .head,.preview .head{justify-content:space-between}
.scale,.lane,.lanes{position:relative}
.scale,.lane{border-left:1px solid var(--grid);border-right:1px solid var(--grid);cursor:crosshair}
.scale{height:36px;container:ruler / inline-size}
.scale span{position:absolute;transform:translateX(-50%);top:8px;font:12px/20px Consolas,monospace;color:#c9d0d8;pointer-events:none}
.scale span:first-child{transform:none}
.scale span:last-child{transform:translateX(-100%)}
/* Zoom can turn a three-digit label into a fractional time. Use the
   remaining ruler width after the track controls, including scrollbars. */
@container ruler (max-width:820px){.scale span:nth-child(even){display:none}}
@container ruler (max-width:420px){.scale span:not(:first-child):not(:nth-child(5)):not(:last-child){display:none}}
@container ruler (max-width:200px){.scale span:not(:first-child):not(:last-child){display:none}}
@container ruler (max-width:140px){.scale span{font-size:11px}.scale span:first-child{top:0}.scale span:last-child{top:15px}}
.lane{background-image:linear-gradient(90deg,var(--grid) 1px,transparent 1px);background-size:12.5% 100%;background-position:-1px}
.row{min-height:48px;--track:#70dabb}
.color1{--track:var(--sun)}.color2{--track:#86c5ff}.color3{--track:#ff8684}
.color4{--track:#c9d0d8}.color5{--track:#afbfce}.color6{--track:#f1f5f9}.color7{--track:#66b1ff}
.row.chosen{background:#192e43;box-shadow:inset 3px 0 var(--track)}
.row .head{gap:3px}
.board .lighting{min-height:32px}
.board .lighting .head{gap:9px}
.board .lighting .head span{font-size:12px;flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.board .lighting .head b{flex:none}
.board .lighting .lane{overflow:hidden}
.board .lighting .light-clip{top:7px;bottom:7px;min-width:3px;opacity:.78}
.board .lighting .light-clip[aria-current=true],.board .lighting .light-clip:hover{opacity:1;box-shadow:inset 0 0 0 1px var(--ink),0 0 0 1px currentColor}
.track{flex:1;min-width:0;gap:8px;color:white;font-size:14px!important;text-align:left;padding-left:0!important}
.track span,.preview .head span,.subhead h2{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.row b{color:var(--track);font: bold 12px Consolas,monospace}
.bridge{position:absolute;top:7px;height:4px;border-top:2px dashed var(--track)}
.board.compact .bridge{top:5px}
.board .clip{position:absolute;top:11px;bottom:11px;min-width:2px;max-width:100%;padding:0;border:none;border-radius:3px;background:var(--track)}
.board .clip:hover:not(:disabled){background:var(--track);box-shadow:0 0 0 2px white;border:none}
.hidden .track{color:var(--label)}
.sr{position:absolute;width:1px;height:1px;padding:0;overflow:hidden;clip-path:inset(50%)}
.mask,.track i{display:inline-flex;align-items:center;gap:3px;flex:none;color:var(--track)}
.mask{margin-left:auto}
.mask em{font:12px Consolas,monospace;overflow:hidden;text-overflow:ellipsis;max-width:48px}
.mask em:empty{display:none}
.lane{overflow:hidden}
.result{min-height:40px;background:#122232}
.result .track b{margin-left:auto}
.pairbar{display:grid;grid-template-columns:minmax(0,1fr) auto minmax(0,1fr) auto auto;align-items:center;gap:8px;margin:2px 0 10px 16px;font-variant-numeric:tabular-nums}
.pairbar button{border-color:var(--grid)}
.pairbar .operand{display:flex;align-items:center;gap:8px;min-width:0;height:32px}
.operand span{overflow:hidden;text-overflow:ellipsis}
.operand i{margin-left:auto;color:var(--label)}
.pairtotals{display:flex;gap:16px;font-size:12px;padding-inline:10px}
.pairtotals b{margin-right:3px}
.pairtotals span:first-child b,[data-cmd=paira] b{color:#70dabb}
.pairtotals span:nth-child(2) b,[data-cmd=pairb] b{color:#86c5ff}
.pairtotals span:last-child b{color:var(--sun)}
.pairbar small{color:var(--label);font-size:12px}
@media(max-width:960px){
 .pairbar{grid-template-columns:minmax(0,1fr) auto minmax(0,1fr) auto;margin-left:9px}
 .pairtotals{grid-row:2;grid-column:1/-1;justify-content:space-around;gap:4px;padding:0}
}
@media(max-width:520px){
 .pairtotals b{display:block;margin:0}.pairtotals span{text-align:center}
 .pairbar,.pairbar .operand{gap:4px}.pairbar .operand{font-size:12px;padding-inline:5px}
 .operand i{display:none}
}
.result[data-series=minus]{border-top:2px solid #657e96;--track:#70dabb}
.result[data-series=reverseMinus]{--track:#86c5ff}
.result[data-series=xor]{--track:var(--sun)}
.result[data-series=any]{border-top:2px solid #657e96;--track:#70dabb}
.result[data-series=all]{--track:#86c5ff}
.result[data-series=coincidence]{--track:#ff8684}
.result[data-series=gaps]{--track:var(--sun)}
.result .clip{top:11px;bottom:11px;border-radius:2px}
.result[data-series=gaps] .clip{border:1px solid var(--track);background:repeating-linear-gradient(120deg,#f4f76436 0 3px,#f4f7640a 3px 7px)}
.result.chosen{background:#1d354a}
.row .track:focus-visible,.board .clip:focus-visible{outline:2px solid white;outline-offset:-1px;z-index:2}
.board .clip:focus-visible{box-shadow:inset 0 0 0 2px var(--night)}
.board :is(.track,.clip,.preview .head):focus-visible::after{
 content:attr(title);position:fixed;bottom:16px;left:16px;max-width:min(460px,90vw);
 padding:6px 10px;border-radius:4px;white-space:normal;overflow-wrap:anywhere;
 color:#fcfdfe;font:13px/1.5 Arial,"Microsoft YaHei",sans-serif;
 background:var(--night);border:1px solid #65839e;z-index:6;pointer-events:none
}
.windows .empty{padding-block:20px;text-align:center;color:var(--muted)}
.windows tr:has(.empty){cursor:default}
.windows .subhead small{font-variant-numeric:tabular-nums}
.group-summary,.group-summary span{display:flex;align-items:center;gap:6px;color:var(--muted);font:13px Consolas,monospace}
.group-summary{padding:0 0 10px;gap:16px;flex-wrap:wrap}
.group-summary svg{width:16px;height:16px}
.group-summary strong{color:var(--ink)}
.windows .group-badge{margin-left:8px;padding:2px 5px;font-size:12px;border-radius:4px;background:var(--surface);border:1px solid var(--rule)}
.windows .group-badge:hover{border-color:var(--primary)}
.preview .head{gap:10px;justify-content:flex-start}
.preview .head span{color:white;font-size:14px}
.preview .lane{cursor:default}
.preview .head small{margin-left:auto;white-space:nowrap}
.guide{position:absolute;inset:0 0 0 var(--rail);pointer-events:none}
#line{position:absolute;width:2px;top:-3px;bottom:0;background:var(--red);transform:translateX(-1px)}
#line:before{content:"";position:absolute;left:-5px;top:-3px;border:6px solid transparent;border-top:9px solid var(--red)}
.scrub{height:42px;border-block:1px solid var(--rule);gap:0}
.scrub span{width:var(--rail)}
.scrub input{flex:1;min-width:0;margin:0;height:4px;cursor:ew-resize;accent-color:var(--blue)}
.totals{gap:12px 32px;flex-wrap:wrap;padding:14px 0 14px 20px;font-size:13px;color:#d5e1ed}
.totals b{font-size:15px;color:white}
.caption{margin-left:auto}
.detail{display:grid;grid-template-columns:minmax(0,1.65fr) minmax(320px,1fr);gap:18px;margin-top:20px}
article{background:var(--card);border:1px solid var(--rule);padding:0 20px 14px}
.subhead{min-height:62px;gap:6px}
.subhead h2{font-size:17px;margin:0 auto 0 0}
.subhead small{margin-right:8px;white-space:nowrap}
.windows .subhead{display:grid;grid-template-columns:minmax(0,1fr) repeat(3,auto);gap:0 6px;padding-block:6px}
.windows .subhead h2,.windows .subhead small{grid-column:1;max-width:100%;overflow:hidden;text-overflow:ellipsis}
.windows .subhead h2{grid-row:1}
.windows .subhead small{grid-row:2}
.windows .subhead button{grid-row:1/3}
table{border-collapse:collapse;width:100%;text-align:right}
td,th{padding:7px 12px;border-top:1px solid var(--rule)}
th{background:var(--surface);font-size:12px;font-weight:normal;color:var(--muted)}
th:first-child,td:first-child{text-align:left}
td button{color:var(--primary);padding:0;border:0;background:none}
tbody tr,summary{cursor:pointer}
tbody tr:hover,tr.current{background:#007bff15}
dl{margin:0;display:grid;grid-template-columns:auto auto;gap:7px;padding-block:12px;border-block:1px solid var(--rule)}
dd{text-align:right;margin:0}
.warn{color:var(--warn)}
.hash{margin-top:13px}
.sources code{display:block;color:var(--ink);overflow-wrap:anywhere;line-height:1.4;margin:4px 0 10px}
summary{color:var(--primary);margin-bottom:8px}
.event{border-top:1px solid var(--rule);padding-top:10px;margin-top:4px}
.event summary{display:flex;flex-wrap:wrap;align-items:center;gap:5px 14px;list-style:none;font-variant-numeric:tabular-nums}
.event summary span{display:inline-flex;align-items:center;gap:6px}
.event summary span:first-child{margin-right:auto;font-weight:bold}
.event svg{width:16px;height:16px}
.event summary::after{content:"";width:6px;height:6px;border:solid currentColor;border-width:0 1.5px 1.5px 0;transform:rotate(45deg)}
.event[open] summary::after{transform:rotate(225deg)}
.event-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(214px,100%),1fr));gap:8px}
.event-grid section{padding:10px 12px;background:var(--surface);border-radius:6px;min-width:0}
.event-grid strong,.event code,.event .duration{color:var(--ink)}
.event-grid span{display:block;margin-bottom:7px;overflow-wrap:anywhere}
.event-grid div,.duration{display:flex;align-items:baseline;gap:4px 8px;flex-wrap:wrap;justify-content:space-between}
.event p{margin:6px 0 3px}
.event code{font-size:12px;overflow-wrap:anywhere}
.duration{justify-content:flex-start;padding-top:8px}
.duration span{margin-left:auto}
.event .solve{display:block}
@media(max-width:480px){
 .event summary{display:grid;grid-template-columns:1fr auto auto;gap:2px 8px}
 .event summary span:first-child,.event summary::after{grid-row:1/3}
 .event summary::after{grid-column:3}
 .duration span{width:100%}
}
@media(max-width:950px){
 #app{--rail:238px}.row .head{padding-left:10px}.detail{grid-template-columns:minmax(0,1fr)}
 .caption{margin-left:0}.lead{padding:18px 0}.totals{gap:8px 18px}
 .duration-fields:has(input){display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr) 32px 32px}
 .duration-fields input{width:100%}
 .duration-fields .ordinal{grid-column:1;justify-self:end}
 .duration-fields .gap-rule{grid-column:2;justify-self:stretch}
 .duration-fields .gap-rule label{flex:1}
 .duration-fields .ordinal input{width:9ch}
 .duration-fields .apply{grid-column:3}
 .duration-fields [role=alert]{grid-column:1/-1}
}
@media(max-width:660px){
 .duration-fields .ordinal,.duration-fields .gap-rule{grid-column:1/3;justify-self:end}
 .duration-fields .gap-rule input{width:18ch}
 .duration-fields .apply{grid-row:2}
 .duration-fields:has(input)>button:last-of-type{grid-column:4;grid-row:2}
 #app{--rail:154px;font-size:13px}
 .wrap{width:94%}.nav{height:54px;gap:7px}.nav img{width:30px;height:30px;margin-right:3px}.nav strong{font-size:18px}
 .crumb,.connection,.ruler .head span{display:none}
 .lead{gap:12px}.dates{font-size:11px}h1{font-size:24px}.controls{gap:6px;width:100%}
 .controls{display:grid;grid-template-columns:minmax(0,1fr) auto}
 .controls select{min-width:0;padding:5px;font-size:13px}
 .controls #view:not(:only-of-type){grid-column:1/-1}
 .controls .primary{padding:9px 12px}
 .bar{padding:10px 0 10px 9px;gap:6px}.board{padding-right:10px}
 .tools{margin-left:0;flex:1 1 100%;justify-content:flex-end;flex-wrap:wrap}
 .board .tools button{padding-inline:6px}
 .duration-fields{padding-left:9px;gap:6px;display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr) auto auto}
 .duration-fields label{gap:3px;font-size:12px}
 .duration-fields input{width:100%;padding-inline:4px}
 .duration-fields [role=alert]{grid-column:1/-1}
 .duration-value{grid-column:1/4;justify-self:end;max-width:100%}
 .board.compact .track b{line-height:1}
 .board.compact .track{line-height:1.15}
 .tools [data-cmd=compact]{margin-right:auto}.board .head,.scrub span{padding-inline:6px 2px}
 .row .head{gap:0}.board .head button{padding:6px 2px;min-width:22px}
 .board .track{padding:0;min-width:0;font-size:12px!important;gap:4px}
 .board .row:not(.result) .track{display:grid;grid-template-columns:auto minmax(0,1fr);gap:1px 3px}
 .row:not(.result) .track span:not(.sr){grid-column:1/-1;grid-row:2}
 .row .mask{grid-column:2;grid-row:1}
 .mask em{max-width:35px;font-size:11px}
 .result .track{padding-inline:2px 6px!important}
 .board.compact .row:not(.result){min-height:42px}
 .preview .head{gap:5px}.preview .head small{display:none}.preview .head span{font-size:11px}
 .row:not(.result){min-height:52px}
 .totals{padding:10px 0 10px 10px;gap:6px 14px;font-size:12px}.caption{margin-left:auto}
 article{padding-inline:10px}.detail{margin-top:12px;gap:12px}
 td,th{padding:8px 2px;font-size:12px}.subhead{min-height:52px}.subhead h2{font-size:15px}
}
@media(max-width:460px){
 .duration-fields:has(input){grid-template-columns:minmax(0,1fr) 32px;gap:8px 12px}
 .duration-fields label{grid-column:1;gap:8px;font-size:14px}
 .duration-fields .apply{grid-column:2;grid-row:1}
 .duration-fields:has(input)>button:last-of-type{grid-column:2;grid-row:2}
 .duration-fields .ordinal{grid-row:3;grid-column:1;justify-self:stretch}
 .duration-fields .ordinal label{flex:1}
 .duration-fields .ordinal input{width:100%}
 .duration-fields .gap-rule{grid-row:4;grid-column:1/-1;justify-self:stretch}
 .duration-fields .gap-rule input{width:100%}
 .duration-fields [role=alert]{grid-row:5}
 .windows .group-badge{margin-left:4px;padding:1px 3px;font-size:11px}
 .duration-fields input{padding-inline:8px}
}
@media(max-width:390px){
 /* Keep Fit on the same row as Zoom when the pair selector is available. */
 .bar .tools:has([data-cmd=pair]){gap:2px}
 .tools:has([data-cmd=pair]) code{width:39px}
 .tools:has([data-cmd=pair]) button:last-child{margin:0}
 #app .bar .tools:has([data-cmd=pair]) button:has(>svg){width:28px;height:30px}
}
@media(max-width:360px){
 .bar .tools,.bar .player{gap:2px;justify-content:space-between;width:100%}
 .tools code{width:39px}.tools button:last-child{margin:0}
 .board .player small{white-space:nowrap;font-size:11px}
 #time{margin:0 2px;font-size:14px}
 #app .bar button:has(>svg){width:29px;height:30px}
 .windows table td,.windows table th{font-size:11px;padding-inline:1px}
}
/* The scene is the full surface. Independent floating windows share
   the same logical-pixel bounds with the desktop renderer. */
#app{padding:0;min-height:0}
.work{position:relative;height:100dvh;overflow:hidden;background:var(--night);--edge:12px;--bar:52px}
.work header{position:absolute;z-index:8;inset:var(--edge) var(--edge) auto;border:1px solid #34465b;border-radius:9px;background:#0d1721f5;box-shadow:0 4px 14px #0002}
.work .wrap{width:100%;max-width:none;margin:0}
.work .notice:not(:empty){position:absolute;z-index:9;top:calc(var(--edge) + var(--bar) + 8px);left:50%;transform:translateX(-50%);width:max-content;max-width:60%;border-radius:5px;font-size:12px;max-height:42px;overflow:auto;background:var(--card);padding:3px 16px;border-bottom:1px solid var(--rule)}
.work .nav{height:52px;padding:0 16px;gap:12px}
.work .nav strong{font-size:19px}
.nav .crumb{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.nav img{height:30px;width:30px}
.nav .controls{gap:6px;flex-wrap:nowrap}
.nav select{min-width:0;max-width:17vw;height:32px;background:#162638;border-color:#34465b;color:#fcfdfe;padding:0 8px;font-size:13px}
#app .nav .controls button.primary{width:32px;height:32px}
.world{position:absolute;inset:0;display:flex}
[data-float]{position:absolute;display:flex;flex-direction:column;min-height:0;border-radius:9px;box-shadow:0 10px 30px #0004;overflow:hidden;background:var(--card);border:1px solid var(--rule)}
.shut .objects,.work:not(.tracking) .dock,.work:not(.inspecting) .inspector{display:none}
.titlebar{display:flex;align-items:center;flex:none;gap:6px;padding:0 4px 0 12px;border-bottom:1px solid var(--rule);user-select:none}
.grip{cursor:grab;touch-action:none;flex:1;min-width:0;line-height:34px;font-size:13px;font-weight:bold}
.grip:active{cursor:grabbing}
#app .titlebar button:has(>svg){background:transparent;border:none;color:inherit;width:28px;height:28px}
#app .titlebar button:has(>svg):hover{color:var(--primary);background:var(--surface)}
.titlebar button svg{width:16px;height:16px}
.titlebar small,#coordinates small{color:var(--muted);font-weight:400}
.objlist{flex:1;min-height:46px;overflow:auto;padding:6px 0}
#app .objlist button{display:flex;gap:10px;align-items:center;justify-content:flex-start;width:100%;height:34px;min-height:32px;border:0;border-left:3px solid transparent;padding:0 12px;border-radius:0;text-align:left;color:var(--ink)}
.objlist button span{flex:1;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.objlist svg{color:var(--muted);width:17px;height:17px;flex:none}
.objlist button[data-linked=true] svg{color:var(--primary)}
#app .objlist button:hover,#app .objlist button[aria-pressed=true]{background:var(--surface);border-left-color:var(--primary);color:var(--primary)}
#coordinates{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:6px;max-height:45%;overflow:auto;padding:12px 16px;border-top:1px solid var(--rule)}
#coordinates:empty{display:none}
#coordinates strong{overflow:hidden;text-overflow:ellipsis}
#coordinates code{grid-column:1/-1;white-space:pre;font-size:13px}
#stage{position:relative;flex:1;min-width:0;isolation:isolate;overflow:hidden;container-type:size;background:radial-gradient(ellipse at center,#142f4d,#09131e 72%);color:#fcfdfe}
.dark #stage{background:radial-gradient(ellipse at center,#122a44,#060e16 72%)}
.viewport{position:absolute;inset:0}
.work.maximized :is(header,[data-float],.scene-tools> :not([data-cmd=maximize],.readout),.camera){display:none}
.work.maximized .scene-tools{top:var(--edge);justify-content:flex-end}
#earth,#anchors,.beam{position:absolute;inset:0;width:100%;height:100%}
#earth{cursor:grab;touch-action:none;filter:drop-shadow(0 0 12px #007bff56)}
#earth:active{cursor:grabbing}
#anchors,.beam{pointer-events:none}
.beam{stroke:var(--sun);stroke-width:2}
.beam.chain{stroke:var(--track,#70dabb)}
.chain-bar{display:flex;align-items:center;gap:5px;flex-wrap:wrap;padding:4px 10px;background:var(--night);border-top:1px solid var(--rule)}
.chain-bar label{display:inline-flex;align-items:center;gap:5px;font-size:12px}
.chain-bar input{width:76px;padding:3px 6px;border:1px solid var(--rule);background:transparent;border-radius:4px;color:inherit;font:13px Consolas,monospace}
.chain-bar button[aria-pressed=true],.chain button.head[aria-pressed=true]{background:#192e43;color:#86c5ff}
#app .row.chain button.head{display:flex;align-items:center;width:100%;height:auto;padding:0 12px 0 18px;gap:8px;justify-content:flex-start;min-width:0}
.chain button.head svg{flex:none}
.chain button.head span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.chain button.head small{margin-left:auto}
.chain .lane .clip{color:#0d1721;font:bold 12px Consolas,monospace;overflow:hidden;white-space:nowrap;text-align:left;text-indent:4px}
.chain .expired{position:absolute;inset:0 0 0 auto;background:repeating-linear-gradient(120deg,#ff8684 0 3px,#7d2836 3px 6px)}
#app button.pin{position:absolute;transform:translate(-50%,-50%);width:15px;height:15px;padding:0;pointer-events:auto;border-radius:100%;border:2px solid #0d1721;color:#09131e;background:#70dabb;box-shadow:0 0 0 1px #fcfdfe;overflow:visible}
#app .pin[data-orbit=true]{width:24px;height:24px;background:#fcfdfe}
#app .pin[aria-pressed=true],#app .pin:hover{z-index:2;background:var(--sun);box-shadow:0 0 0 2px #f4f76480}
.pin svg{width:11px;height:11px}
.pin[data-orbit=true] svg{width:17px;height:17px}
.pin span{display:none;position:absolute;left:calc(100% + 7px);top:50%;transform:translateY(-50%);max-width:100px;overflow:hidden;text-overflow:ellipsis;padding:1px 6px;border-radius:3px;font:12px/18px Consolas,monospace;background:#09131eee;color:white;pointer-events:none}
.pin:is(:hover,:focus,[aria-pressed=true],[data-orbit=true]) span{display:block}
.pin[data-inward=true] span{left:auto;right:calc(100% + 7px)}
.scene-tools,.camera{position:absolute;z-index:3;display:flex;align-items:center;gap:6px;pointer-events:none}
.scene-tools{top:calc(var(--bar) + var(--edge) + 12px);left:var(--edge);right:var(--edge);text-shadow:0 1px 3px #000;font:bold 13px Consolas,monospace}
.scene-tools .fill{flex:1}
#reference,#frame-status{font:12px Arial,sans-serif;color:#afbfce}
.camera{right:var(--edge);top:50%;transform:translateY(-50%);flex-direction:column}
#stage :is(.scene-tools,.camera) button{background:#0d1721db;border:1px solid #34465b;color:#fcfdfe;pointer-events:auto}
#stage button svg{max-width:18px;max-height:18px}
#stage :is(.scene-tools,.camera) button:is(:hover,[aria-pressed=true]){color:#86c5ff;border-color:#66b1ff;background:#162638}
.readout{display:flex;align-items:center;gap:6px;margin-left:10px;flex-wrap:wrap;font:12px Consolas,monospace;text-shadow:0 1px 2px var(--night)}
.work.maximized .readout{margin-left:0;margin-right:auto}
.work:has(.notice:not(:empty)) .readout{display:none}
.work .detail{display:flex;flex:1;flex-direction:column;overflow:auto;padding:0;gap:1px;background:var(--rule)}
.work .detail article{flex:none;border-radius:0;box-shadow:none;padding:12px}
.dock{background:var(--night);color:#fcfdfe;--rule:#34465b}
.dock-body{flex:1;min-height:0;overflow:auto;scrollbar-width:thin}
.dock .board{height:100%;border-radius:0;display:flex;flex-direction:column;overflow:visible}
.dock .board>*{flex:none}
.dock .board .tracks-scroll{min-height:42px;flex:1 0 42px;overflow-y:auto;scrollbar-width:thin;scrollbar-color:#526983 var(--night)}
.work .tracks-scroll .row{min-height:36px}
.work .tracks-scroll .clip{top:7px;bottom:7px}
.work .compact .row{min-height:29px}
.work .compact .clip{top:5px;bottom:5px}
.work .bar{padding-block:5px}
.offsetbar,.offsetfield,.offsetfield label,.offsetnav{display:flex;align-items:center;gap:5px;min-width:0}
.offsetbar{padding:0 0 5px 14px;flex-wrap:wrap;gap:4px 10px;font-variant-numeric:tabular-nums;font-size:12px}
.offsetbar button{border-color:var(--grid)}
#app .offsetbar .offsetsource{display:flex;align-items:center;gap:6px;min-width:0;max-width:235px;width:auto;padding:0 7px}
.offsetsource span,.schedule code{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
.offsetsource svg{flex:none}
.offsetfield input{width:20ch;min-width:0;border-radius:4px;border:1px solid var(--rule);font:13px Consolas,monospace;color:inherit;background:var(--night);padding:3px 5px;height:30px}
.offsetbar [role=alert],.offsetstatus{color:var(--sun);overflow-wrap:anywhere}
.offsetfield [aria-invalid=true]{border-color:var(--sun)}
.schedule{--track:var(--sun)}
.schedule .head{color:var(--sun);min-width:0;white-space:nowrap}
.schedule .head svg{flex:none}
.board .schedule .offset,.board .schedule .offset:hover:not(:disabled){background:transparent;box-shadow:inset 0 0 0 1.5px var(--primary)}
.board .schedule .offset[aria-pressed=true],.board .schedule .offset:hover:not(:disabled){box-shadow:inset 0 0 0 2px var(--sun)}
.board .schedule .cutstart{border-left:3px solid var(--sun)}
.board .schedule .cutend{border-right:3px solid var(--sun)}
@media(max-width:820px){
 .offsetbar{padding-left:9px;gap:4px 6px}
 #app .offsetnav button:has(>svg){width:28px;height:28px}
 .offsetnav{gap:3px}
}
@media(max-width:540px){
 .offsetbar small,.schedule code{display:none}
 .offsetsource span{display:none}
 #app .offsetbar .offsetsource{gap:3px;padding-inline:3px}
 .offsetfield{flex:1 1 188px}
 .offsetfield label{flex:1}
 .offsetfield input{flex:1;width:0}
 .offsetnav{flex:none}
 .offsetstatus{font-size:11px}
 .schedule .head{gap:4px}
 .work .tools:has([data-cmd=schedule]){gap:1px}
}
.work .scale{height:30px}
.work .scale span{top:4px}
.work .scrub{height:27px}
.work .totals{padding-block:3px;font-size:12px}
.work .totals b{font-size:13px}
.work .preview .row{min-height:36px}
.work .preview .bar{padding:8px 16px}
@media(max-width:1080px){
 .work .nav{padding:0 10px;gap:7px}
 .work .connection{display:none}
}
@media(max-width:820px){
 .work{--edge:6px;--bar:82px}
 .work .nav .orbit{height:32px}
 .work .nav{display:flex;height:82px;align-content:center;min-height:46px;flex-wrap:wrap;gap:6px;padding-block:5px}
 .nav .crumb{display:block;max-width:calc(100% - 244px);padding-left:8px}
 .nav .controls{display:flex;order:5;width:100%}
 .nav .controls select{max-width:none;flex:1;width:0}
 .work .notice:not(:empty){padding-inline:9px;top:calc(var(--bar) + 58px);max-width:96%}
 .work .bar{gap:4px}
 .work .tools{flex-wrap:wrap}
 .work .tools:has([data-cmd=schedule]){gap:2px}
 .work .tools:has([data-cmd=schedule]) code{width:30px}
 .work .tools:has([data-cmd=schedule]) button:last-child{margin-left:0}
 .work .tracks-scroll .row{min-height:44px}
 .work .board .tracks-scroll .clip{top:10px;bottom:10px}
 .work .totals{display:none}
 .work .camera{right:6px;gap:4px}
 .readout{font-size:11px}
}
@media(max-width:540px){
 .work:not(.maximized) .readout{order:1;flex-basis:100%;margin-left:2px;min-height:16px}
 .work:not(.maximized) .scene-tools{flex-wrap:wrap;row-gap:3px}
 .work .nav .crumb{display:none}
 .work .scale span:first-child{top:1px}
}
@media(max-width:350px){
 #app .work .bar .tools button:has(>svg){width:26px}
 .work .bar .tools:has([data-cmd=schedule]){gap:1px}
}
@media(max-height:590px),(max-width:540px) and (max-height:720px){
 .work .totals{display:none}
 .work .camera{flex-direction:row;top:calc(var(--bar) + var(--edge) + 54px);transform:none}
}
@media(max-width:540px) and (max-height:720px){
 .work .camera{top:156px}
}
.bar .chain-bar{border:0;padding:0;flex-wrap:nowrap;min-width:0;gap:4px}
.work .tracks-scroll .row.chain{min-height:32px}
.work .board .tracks-scroll .chain .clip{top:5px;bottom:5px}
.work .compact .tracks-scroll .row.chain{min-height:28px}
.work .board:has(.chain-bar) .totals{flex-wrap:nowrap;overflow:hidden;white-space:nowrap}
@media(max-height:900px){
 .work .board:has(.chain-bar) .totals{display:none}
 .work .board:has(.chain-bar) .scrub{height:22px}
}
@media(min-width:631px) and (max-height:800px){
 .work .tracks-scroll .row.chain{min-height:28px}
}
@media(max-width:1170px){
 .bar .chain-bar small{max-width:128px;line-height:15px}
 .work .bar:has(.chain-bar) .tools,.work .bar:has(.chain-bar) .player{gap:2px}
}
@media(max-width:970px){
 .bar .chain-bar small{display:none}
}
@media(max-width:820px){
 .work .bar:has(.chain-bar){display:grid;grid-template-columns:minmax(0,1fr) auto;gap:4px}
 .work .bar:has(.chain-bar) .tools{grid-area:1/2;flex-wrap:nowrap}
 .bar .chain-bar{grid-column:1/-1}
 .bar .chain-bar small{display:inline;max-width:none}
}
@media(max-width:630px){
 .work .bar:has(.chain-bar){grid-template-columns:auto minmax(0,1fr);padding:3px 0 3px 6px}
 .work .bar:has(.chain-bar) .player{width:auto}
 .work .bar:has(.chain-bar) .tools{min-width:0;justify-content:flex-start;overflow-x:auto;scrollbar-width:thin}
 .work .bar:has(.chain-bar) .tools code{flex:none}
 .bar .chain-bar small{max-height:32px;overflow:auto;white-space:normal}
 .work .board:has(.chain-bar) .scrub{height:22px}
 #app .row.chain button.head{font-size:12px;padding:0 5px;gap:4px}
 #app .row.chain button.head svg{width:14px;height:14px}
 .work .tracks-scroll .row.chain{min-height:34px}
}
@media(max-width:390px){
 .bar .chain-bar small{font-size:11px;line-height:14px}
 .bar .chain-bar input{width:65px;padding-inline:2px}
}
.pin span:has(b){max-width:155px;width:max-content;white-space:nowrap}
.pin span b{display:block;overflow:hidden;text-overflow:ellipsis;max-width:100%;font-weight:400}
@media(max-width:520px){
 .pin span:has(b){max-width:97px}
}
.work .tracks-scroll .row.lighting{min-height:32px}
.work .board .tracks-scroll .lighting .light-clip{top:6px;bottom:6px}
@media(max-width:820px){
 .work:not(:has(.nav .controls)){--bar:46px}
 .work .nav:not(:has(.controls)){height:46px}

 .work .board.light-only .bar{flex-wrap:nowrap;gap:4px}
 .work .board.light-only .bar :is(.player,.tools){flex:none;width:auto;gap:3px;flex-wrap:nowrap}
 .work .board.light-only .player small{white-space:nowrap;font-size:11px}
 .work .board.light-only .tools{margin-left:auto}
 .work .board .lighting .head{gap:4px}
 .work .board .lighting .head small{font-size:10px}
}
@media(max-width:370px){
 .work .board.light-only .player small{display:none}
}
"#;
