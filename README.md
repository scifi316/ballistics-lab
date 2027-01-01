<img src="docs/icon.png" alt="App icon: a bullet coming through a steel plate" width="120" align="right">

# Ballistics Lab

A Windows app that simulates bullets hitting armor in 3D with millions of particles, then plays the result back as a side profile, an x-ray and a 3D cutaway.
You can change the bullet, every armor layer and every material.

**It is an estimate, not a rating.** Use it to learn, to compare ideas, and to pick what to send to a lab. Never decide what is safe to wear from it.

![A 7.62 mm bullet going through hex alumina tiles backed by UHMWPE, cut open](docs/tiles-3d.gif)

*A 7.62 mm bullet at 847 m/s going through hex alumina tiles backed by UHMWPE, cut open to show the inside.*

- 104 bullets (handgun, rifle from .17 HMR to .408 CheyTac and .50 BMG, subsonic, armor piercing with steel, tungsten and carbide cores, shotgun, fragments) and 81 materials, all editable, with search and filters
- Sheets of any size: rectangle, rounded, circle or hexagon, in one piece or as square, brick or hex tiles
- Up to three shots, each with its own bullet, speed, angle and position
- A search for the speed at which a bullet starts to go through
- Color by material, speed, stress, strain, heat, damage or pressure; saves images
- 4K videos with the bullet cut open, the live state of every armor layer, a timeline of events, a slower ending and the result
- An optional head of skin and ballistic gelatin behind the armor
- Pause and continue, also after a restart; finished runs can go on for longer
- A run manager to compare, sort, filter and delete runs
- A custom view with up to four panes, such as speed and damage at once, recorded together, and nine backgrounds
- Total thickness and weight of the armor at a glance, and live CPU, GPU and memory use
- A developer console in its own window: errors, warnings and info, and the energy balance of the running simulation

**[Download the latest release](https://github.com/scifi316/ballistics-lab/releases/latest)** (Windows, includes seven calculated examples)

## See it in action

A video saved by the app:

![A video with four views of a 7.62 mm bullet going through ceramic tiles, the bullet cut open, the state of each layer and a timeline](docs/video.gif)

Most of these are examples that come with the app:

<table>
<tr>
<td width="50%" valign="top"><img src="docs/uhmwpe.gif" alt="A 9 mm bullet pushing a deep bulge into a UHMWPE sheet, with an x-ray below" width="100%"><br><b>Stopped:</b> 9 mm on 8 mm UHMWPE. Section above, x-ray below; the dashed line is the head.</td>
<td width="50%" valign="top"><img src="docs/ar500.gif" alt="A .44 Magnum bullet flattening against a steel plate, with an x-ray below" width="100%"><br><b>Stopped:</b> .44 Magnum hollow point flattening on 1/8 in AR500 steel.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/steel.gif" alt="A 9 mm bullet punching through a mild steel sheet" width="100%"><br><b>Went through:</b> 9 mm punching a plug out of 1/8 in mild steel.</td>
<td width="50%" valign="top"><img src="docs/angled.gif" alt="A 9 mm bullet sliding along a steel plate after an angled hit" width="100%"><br><b>Deflected:</b> 9 mm hitting 1/8 in AR500 at 45°.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/three.gif" alt="Three bullets hitting one sheet, one after the other" width="100%"><br><b>Three shots</b> on one sheet of UHMWPE backed with 7075 aluminum, each hitting what the last one left.</td>
<td width="50%" valign="top"><img src="docs/playback.jpg" alt="The app playing back a finished run" width="100%"><br><b>The app:</b> settings on the left, playback and event timeline in the middle, results on the right.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/head.gif" alt="A 9 mm bullet going through thin steel into a block of skin and gelatin, colored by speed above, in 3D below" width="100%"><br><b>With a head:</b> 9 mm through 2 mm of mild steel into skin and gelatin. Speed above, 3D below.</td>
<td width="50%" valign="top"><img src="docs/runs.jpg" alt="A table of runs with outcome, bulge, weight, time and storage" width="100%"><br><b>Run manager:</b> compare, sort, filter and delete runs.</td>
</tr>
</table>

## What you need

An NVIDIA graphics card is required to calculate. Without one you can still open and play recordings.

| | Minimum | Recommended | For big sheets and fine detail |
|---|---|---|---|
| Graphics card | GTX 16 or RTX 20 series, 6 GB | RTX 3060 12 GB, RTX 4070 or RTX 5070 | RTX 3090, 4090, 5080 or better, 16 GB or more |
| Expect | roughly 3 to 8 times the times below | roughly 1.5 to 3 times | about the times below |
| Memory (RAM) | 8 GB | 16 GB | 32 GB |
| Processor | 4 cores | 6 cores or more | 8 cores or more |
| Disk | 5 GB free | SSD, 50 GB free | NVMe SSD, 100 GB or more free |
| System | Windows 10 or 11, 64-bit, NVIDIA driver 528 or newer | same | same |

Only an RTX 3090 Ti has been tested. The figures for other cards are estimates from their memory speed and computing power.
The graphics card matters most: its memory speed sets the pace. More graphics memory allows larger sheets and finer detail: allow about 1 GB, plus 0.25 GB for every million particles. The app shows the particle count and a rough time (for a 3090 Ti) before you start.

Times on an RTX 3090 Ti with nothing else using the card:

| Example | Grid | Particles | Time | Recording |
|---|---|---|---|---|
| .44 Magnum on AR500, 100 mm sheet | 0.4 mm | 0.7 million | 2 s | 53 MB |
| 7.62 mm through hex tiles, 130 mm sheet | 0.45 mm | 1.9 million | 6 s | 54 MB |
| 9 mm on UHMWPE, 150 mm sheet | 0.4 mm | 1.9 million | 17 s | 129 MB |
| Three shots, 160 x 120 mm sheet | 0.7 mm | 3.9 million | 26 s | 275 MB |

To keep runs short on a smaller card: use the Draft or Quick grid, a smaller sheet, and straight-on shots at the center. Those are symmetric, so only a quarter has to be calculated. Games and other heavy programs on the same card can slow a run several times over.

## Set it up

1. Update your NVIDIA driver from [nvidia.com/drivers](https://www.nvidia.com/drivers).
2. Download the zip file from the [latest release](https://github.com/scifi316/ballistics-lab/releases/latest).
3. Extract all of it to a folder you can write to, such as `Documents\Ballistics Lab`. Not `Program Files`: runs are saved next to the program.
4. Double-click `Ballistics Lab.exe`. The program is not code-signed, so Windows may say it protected your PC. Choose **More info**, then **Run anyway**, or build it yourself as described below.
5. Click one of the **Examples** at the bottom of the run list on the right to see what a finished run looks like.

There is nothing to install. To remove it, delete the folder.

### New versions

When a new version is out, a blue button next to the name at the top says so. It shows what is new. Nothing is downloaded until you say so.

**Update now** (from 1.4.0 on) does the rest: the app downloads a small file, checks it against the SHA-256 that GitHub gives for it, puts the new program in place and opens again. Runs, settings, materials and examples stay as they are. A running simulation can be paused for it and goes on afterwards, or the update waits until it is done. The program before is kept as `data\update\previous.exe`. If you prefer, the app can also update by itself when you close it, or never go online.

To update an older version, or by hand: extract the new zip to a new folder, close the old app, and copy its `data` folder next to the new program.

For this the app asks GitHub for the newest release when it starts and twice a day. It sends nothing about you or your runs. As with any web page, GitHub sees your internet address. To turn it off, click the version number at the top and set **New versions** to **Never look for updates**.

## Your first simulation

![Setting up a new simulation with solid bodies](docs/setup.jpg)

1. Press **New simulation**. The scene is drawn as plain solid bodies while you build it; nothing is calculated yet.
2. Choose a bullet on the left. Under **Edit shape and materials** you can change its size, mass, nose, cavity, jacket, core or hard insert. Its length follows from the mass.
3. Choose an armor stack, or add your own layers: material, thickness, air gap, glue and tiles. Layers run from front to back. The card above them shows the total thickness, the weight and the share of each layer.
4. Set the sheet's shape and size and how its edges are held, then drag the shot to where it should land. Set its speed and angle. **Add** gives you a second and third shot; each is fired once the panel has settled, or at a time you set.
5. Pick the detail. Start with **Quick**, then repeat the interesting cases at **Standard** or **Fine**. If a result changes a lot between the two, trust neither.
6. Press **Run simulation**. The bodies turn into particles and you can watch while it calculates.

Setting tips:

- **Number boxes**: click to type or drag sideways. Nothing changes until you press Enter or click elsewhere, Esc takes it back, and a number out of range turns red and shows the limits. Lengths also take inches, such as `1/8 in`.
- **Gap to head** draws a line behind the armor; the result says if the bulge reaches it.
- **Put a head there** adds a block of skin and ballistic gelatin at that distance, 50 mm deep unless you change it. The result then says how far the skin is pushed in, if it breaks, and how deep the bullet goes. A run takes about 3 to 6 times as long with it. It is a simple stand-in without a skull and cannot tell how bad an injury would be.
- **Space behind** is how far the bulge may grow. If the result says "Not settled", raise it and run again.
- Every shot is followed for at least 150 µs, so you also see what happens after the outcome is clear.
- **Run time**: normally a run ends when the outcome is clear. Choose **After a set time** to follow it for up to 10,000 µs.
- **Longest time per shot**: if the bulge was still growing when time ran out, raise it. Metal needs 100 to 250 µs, large UHMWPE sheets 400 to 800.
- **Find ballistic limit** fires at several speeds and closes in on where the bullet starts to go through.
- Changing anything while you look at a finished run starts a new simulation based on it.
- **Manage runs** lists all your runs side by side.

## Pause and continue

- **Pause** saves a running simulation and frees the graphics card. **Continue** goes on from there, also after a restart. If you close the app while it calculates, **Pause and close** does the same.
- **Continue for** lets a finished run go on for as long as you choose, without starting over.
- The saved state takes about 25 to 65 MB per million particles. States of finished runs are kept up to 15 GB in total, the newest first; **Clear** frees one by hand. Runs without a saved state cannot go on, but you can run them again with a longer time.

## Playing a run

Events are marked on the timeline: fired, hit, back face starts to move, half speed, tears, reaches the head, skin breaks, largest bulge, outcome. Point at one to read it, click it to go there, or pick it from **Events**.
Scroll on the timeline to zoom, right-drag to move along it, double-click to see all of it, hold Shift while dragging for ten times finer control.

| Key | Does |
|---|---|
| Space | play or pause |
| Left, Right | one step; the **Step** menu sets it to 1 frame or 1 to 100 µs |
| Shift, Ctrl, both, with Left or Right | 5, 10 or 50 steps |
| Up, Down | previous or next event |
| Home, End | start or end |
| F12 | open or close the developer console |

In the 3D view, drag to turn, scroll to zoom and right-drag to move.

**Background** changes what is behind the simulation: dark, black, gray, white, studio, three grids with a line every 10 mm, or your own color. Images and videos include it. In 3D, untick **Head** to see the back of the armor.

**Custom view** shows two to four panes of the same moment. Pick a layout under **Panes**, then choose for each pane a section, 3D view, x-ray or graph, and its color. It starts with speed and damage. Your layout is kept for next time.

## Videos and images

**Save video** records the whole run at the playback speed next to it, in 3840 × 2160 pixels (2880 × 3000 with three panes above each other), so that every pane has at least 860 lines. Besides the view you have open it shows:

- the bullet cut open, with its size, weight, speed and energy
- the armor stack to scale, with the thickness of each layer and what is happening to it right now: intact, under load, straining, denting, plies separating, cracking, tearing, crushed or broken through
- a timeline with all events
- the last part in slow motion, then the result for 4 seconds; the **...** button next to **Save video** changes both

The state of a layer is worked out from the particles around the impact. It needs a recording made with version 1.0 or later. **Save image** saves the current moment in the same layout. Both go to `exports`: MP4 if [ffmpeg](https://ffmpeg.org) is installed, otherwise a much larger AVI.

## Managing runs

Search and sort the run list on the right, or press **Manage runs** for a table. Click a heading to sort by it. Filter by words, outcome, age or size, click rows to select them (Shift-click for a range), then delete them or clear their saved states. Deleting cannot be undone. Runs that are being calculated cannot be selected.

The bar along the bottom shows if a simulation is working, with CPU and GPU use over the last two minutes, the memory this program takes and the graphics memory in use. Point at a figure for details. The result of each new run also lists the memory it needed.

Runs are kept in `data\runs`. The run list shows how much storage each one uses and how long it took to calculate, with the total next to **Runs**.

## Developer console

Press **Console** at the bottom right or F12. It opens as its own window with errors, warnings and info from the app and from every run. Filter by level, search, show one run only, or copy the list. The button turns yellow or red when there is a new warning or error.
The top line shows what the solver watches while it calculates: moving energy and energy used up as a share of what the bullets brought, the fastest piece, loose pieces that left the calculated space, and how often the run was started over. The graphics card adds these up during its normal work, about every ten steps. Everything is also kept in `data\log.txt`.

## Examples

| Example | Outcome in the simulation |
|---|---|
| 1. 9 mm FMJ, 398 m/s, on 8 mm UHMWPE | Stopped, 32 mm bulge |
| 2. .44 Magnum hollow point, 436 m/s, on 1/8 in AR500 | Stopped, 9 mm bulge |
| 3. 9 mm FMJ, 448 m/s, on 1/8 in mild steel | Went through, 122 m/s left |
| 4. 9 mm FMJ, 398 m/s, at 45° on 1/8 in AR500 | Deflected |
| 5. Three 9 mm shots on UHMWPE backed with 7075 aluminum | All stopped, 15 to 20 mm bulge |
| 6. 7.62 mm M80, 847 m/s, on hex alumina tiles and UHMWPE | Went through, 467 m/s left |
| 7. Published test: 20 mm steel cylinder, 200 m/s, on 12 mm Weldox 460E | Stopped, though the published limit is 184.5 m/s: at this grid the model puts it at 207 (+12 %) |

The release has them already calculated. In the source code they are settings only (`examples/*/config.json`), which open in the app ready to run.

## If something goes wrong

| Problem | Try |
|---|---|
| "No NVIDIA card found" | Check that the PC has an NVIDIA card, then update its driver. |
| "Not started: needs about ... GB of graphics memory" | Use a coarser grid or a smaller sheet, or close other programs that use the card. |
| The run is much slower than the estimate | Turn off the head if you don't need it. Close games and other programs using the card. On a laptop, plug it in and make it use the NVIDIA card. |
| "The simulation went unstable" | It already retried with shorter time steps. Use a finer grid, or check edited material values. |
| Runs are not saved | Move the folder somewhere you can write to, not `Program Files`. |
| Anything else | Open the developer console (F12) and look for warnings and errors. Each run's folder in `data\runs` has a `log.txt`. Please open an issue and attach it with `config.json`. |

## Build it yourself

You need [Rust](https://rustup.rs), Visual Studio 2022 or its Build Tools with "Desktop development with C++", and the [CUDA Toolkit](https://developer.nvidia.com/cuda-downloads) (built with 12.8).

```
git clone https://github.com/scifi316/ballistics-lab
cd ballistics-lab
cargo run --release
```

The build finds the newest CUDA toolkit in its usual folder, or the one in `CUDA_PATH`. Setting `BL_QUICK=1` compiles for RTX 30 cards only, which is faster while developing.
The finished program is `target/release/ballistics-lab.exe`. It needs none of these tools to run.

## How it works

- **Particles:** 3D material point method (MLS-MPM/APIC, quadratic splines), 8 particles per cell. The solver is CUDA C++ (`cuda/solver.cu`), driven from Rust.
  The grid is a pool of small blocks and only places with material have one, so memory follows the armor, not the space around it. Particles are kept in memory in grid order,
  and neighboring GPU threads add up their shares before one of them writes to the grid. A run that goes unstable, or in which energy appears from nowhere, repeats itself with shorter time steps.
- **Fine detail follows the shot:** cells are finest around the shot being fired and up to 4 times wider far away. Before the next shot the grid moves and the coarse particles there are split.
  On a 160 x 120 mm sheet this gave bulges within 6 % of keeping every impact fine from the start, in about 30 % less time. "Fine grid: around all shots" switches it off.
- **Time steps:** a step may not be longer than a pressure wave needs to cross a cell, and that wave is fastest in ceramics. All armor layers and the bullet take the same step, a head usually four times that. Layers with different steps gained energy where they pressed on each other for long, so that was given up.
  Contact between layers is worked out at every short step, so momentum stays exact. The head is not calculated until something comes near it. On an RTX 3090 Ti two 400 µs shots of .50 BMG with a head went from 309 to 138 s and from 216 to 167 s, together with the next point.
- **One pass per step:** particles read the grid, update their material and write to the next grid in one go, so speeds and gradients never leave the graphics processor. Volume change and pressure are averaged over the particles that shared a cell when they were last sorted.
  Sums on the grid are whole numbers, two to a 64-bit addition. That takes half the memory operations, and a repeated run gives exactly the same result (in 1.3.0 a rare fault could break this).
- **What limits speed:** on an RTX 3090 Ti a large sheet draws about 437 of 477 W, and the main steps are held back by the card's memory. RT and Tensor cores are not used: the work is scattered memory access
  at full precision, not ray tests or low-precision matrix products. Memory is not short: 12 million particles take about 3 GB.
- **Sheets, tiles, shots:** neighboring tiles never share a velocity field, so they can part and hit each other. Between shots the panel is damped to rest and loose pieces are removed; damage, dents and heat stay.
- **Metals:** Johnson-Cook strength (strain, strain rate, heat), Johnson-Cook fracture, Mie-Grueneisen pressure, spall, melting.
  Shear bands are about 0.1 mm wide, thinner than a grid cell, so damage is sped up in cells where softening from heat catches up with hardening. Titanium does without this: with it the model was far too weak in the tests below.
- **Fiber laminates:** two fiber directions that turn and stretch with the material and break in tension, a weak matrix, softening with heat. Plies slide at a low stress and need energy to peel apart.
  The fiber failure strain scales with the square root of cell size, so the result does not depend on the grid.
- **Ceramics:** Johnson-Holmquist 2, without its bulking term. **Foam:** crush plateau, then lock-up.
- **Contact:** bullet and layers move on separate grids with friction. Glue lines hold until their strength is passed.
  Two bodies touch where they fill most of a cell together. Loose grains and torn films never do, so they touch a solid body earlier, and two clouds of grains hit each other as often as grains of their size and number would.
- **X-ray:** absorption along the line of sight from NIST coefficients at the energy you pick. Lowering "Armor opacity" fades the armor; that part is not physical.

## Checks against published tests

Speed at which the projectile starts to go through (speed range halved five times):

| Test | Published | Simulated | Used for tuning |
|---|---|---|---|
| 20 mm blunt steel, 12 mm Weldox 460E | 184.5 m/s | 191 (+4 %) | yes, shear band |
| 36 mm steel disc, 10 mm 7075-T651 | 194 m/s | 207 (+6 %) | yes, shear band |
| 36 mm steel disc, 5 mm 7075-T651 | 133 m/s | 164 (+23 %) | yes, shear band |
| .30-06 M2 AP, 14.2 mm titanium Grade 5, at a 0.4 mm grid | 704.5 m/s | 651 (-8 %) | yes, no shear band term |
| 14.7 mm blunt titanium rod, 112 g, 6.35 mm titanium Grade 5 | 138 to 185 m/s | 131 | yes, no shear band term |
| 12.7 mm blunt titanium cylinder, 3.8 mm 2024-T3 | 189 m/s | 206 (+9 %) | no |
| 9 mm FMJ, 2 mm steel sheet | 332 m/s | 325 (-2 %) | no |
| 17 gr fragment, 4.1 mm UHMWPE | 565 m/s | 569 (+1 %) | yes, fiber strain |
| 20 mm fragment, 10 mm UHMWPE | 394 m/s | 419 (+6 %) | yes, fiber strain |
| 20 mm fragment, 20 mm UHMWPE | 620 m/s | 590 (-5 %) | no |

All at a 0.8 mm grid unless noted. To repeat them, in PowerShell: `& ".\Ballistics Lab.exe" check limit w12,al10,al5,ti6,al38,crs9,pe4,pe10,pe20 0.8 | Out-Host`, and `ti14 0.4`
The UHMWPE runs have 150 mm of room behind the panel. With less room, the app says "Not settled" when the bulge fills the space while the bullet is still moving fast.

Back-face bulge of UHMWPE (`check bulge zhu,arl9,arlb 0.8`):

| Test | Measured | Simulated | Used for tuning |
|---|---|---|---|
| 9 mm at 335 m/s, 11 mm thick, 300 mm panel | 14.6 mm at 400 µs | 14.3 mm at 400 µs | yes, ply shear and sliding |
| 9 mm FMJ at 436 m/s, 10.7 kg/m², 380 mm panel | 16.3 to 17.1 mm | 16.9 mm | no |
| 5.56 mm steel ball at 406 m/s, 254 mm panel | 3.3 mm | 3.3 mm | no |

The ball test does not state its panel weight; the weight of the other panels in that report was assumed.

Skin and gelatin (`check gel ball 180 0.4 1400 0.05` and `check gel skin 85,90,95,100 0.4 250 0.05`):

| Test | Published | Simulated | Used for tuning |
|---|---|---|---|
| 4.5 mm steel ball at 180 m/s into 10 % gelatin | 85 ± 5 mm deep | 90 mm | strength yes, this speed no |
| 1.1 g fragment, speed at which it breaks the skin | 98 m/s goat skin, 94 a human skin simulant | 85 to 90 m/s | yes, skin strength |

Also checked (`check physics`): momentum is conserved to 0.001 %, the pressure wave in aluminum travels within 2 % of theory, bullet mass is exact.

**What to trust less**

- **Small UHMWPE tiles.** The bulge tests above used panels of 254 mm and up. In the model an 85 mm tile resting on a frame is dragged inward and bulges far more than a large sheet. That makes sense, but no test here confirms the amount.
- **UHMWPE hit by the .44 Magnum.** All bulge tests are 9 mm or smaller.
- **Thin titanium.** Version 1.0 made Grade 5 titanium up to 39 % too weak. Since 1.1 it is checked at 6.35 and 14.2 mm, but not on thinner sheet, and finer grids still make it somewhat weaker. Runs calculated with 1.0 keep their old result; run them again.
- **Stacks of four or more layers from versions up to 1.2.1.** Bullet and layers could sink into each other there, because layers that share a group were given their average density. In four .50 BMG runs the outcome stayed the same and the bulge changed by up to 14 %. Such runs keep their old result; run them again.
- **Loose pieces from versions up to 1.3.1.** Loose grains could sink into solid plates or pass through each other, and torn skin or gelatin could end up inside the bullet. The published tests came out the same after the fix, but results that depend on loose pieces can move: in one shot with a head the skin was pushed in 12 mm instead of 22 mm. Such runs keep their old result; run them again.
- **Energy is checked.** Moving energy plus the energy used up may never exceed what the bullets brought in. A run that breaks this rule starts again with shorter steps, and if that does not help it stops with a message.
- **Carbide cores and armor-piercing bullets.** Weights, speeds and core weights are published, other dimensions are estimated. None of these bullets except the .30-06 M2 AP is compared with a test here.
- Materials marked "unconfirmed" use constants quoted from memory; "estimate" means an engineering guess. That covers aramid, glass and carbon fiber, foam, plastics, rubber, wood, bone and many of the alloys. In particular the untuned laminates look weak.
- Layers thinner than two or three grid cells bend only approximately. Glue strength is approximate.
- Close calls: speeds can be off by 20 to 25 %, and a shot near the limit can flip with the grid.
- **The head.** Skin and gelatin are each tuned to one kind of test. There is no skull, the block is flat, and nothing says how a real head would react. Gelatin resists a bullet somewhat too much on coarse grids. It also resists more when the time steps are shorter: the steel ball above goes 90 mm deep at the normal step and 80 mm at half of it. The step depends on the armor, so compare depths between different stacks with care. Loose bits smaller than a grid cell are slowed by a simple drag and strength rule for their size; no test of bits this small checks it. Versions up to 1.2.1 let them fly through the head untouched.
- Room temperature, flat panels, no clay behind.

Each material lists its source and whether it is published, scaled or an estimate (Materials, Edit).

Bulge: [Zhu et al. 2024](https://www.mdpi.com/2073-4360/16/10/1427); [US Army Research Laboratory report](https://www.govinfo.gov/content/pkg/GOVPUB-D101-PURL-gpo56808/pdf/GOVPUB-D101-PURL-gpo56808.pdf).
Limits: Weldox 460E: Børvik et al. 2001 (limit quoted from memory, not re-read). 7075: [Jung, Lee and Hong 2019](https://pmc.ncbi.nlm.nih.gov/articles/PMC6747804).
Titanium and 2024: [Fernández Silva et al. 2023](https://eprints.whiterose.ac.uk/id/eprint/205749/) for the M2 AP, FAA report DOT/FAA/AR-01/21 (2001) for the blunt projectiles.
UHMWPE 4.1 mm: [Bian et al. 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11548530/) (that test had gelatin behind it, this one air). UHMWPE 10 and 20 mm:
[Nguyen et al. 2015](https://doi.org/10.1016/j.ijimpeng.2014.07.008), as quoted in a search extract. 9 mm on 2 mm steel: a [2022 study](https://www.degruyterbrill.com/document/doi/10.1515/mt-2022-0035/pdf) seen as a search extract, steel grade not known, run here as A36.

## Files

`cuda/solver.cu` physics · `src/sim.rs` geometry, grid, stages · `src/record.rs` shot tracking, outcome, recording · `src/state.rs` saved states for going on later · `src/model.rs` settings and bullets · `src/sheet.rs` outlines, tiles, graded grid ·
`src/app.rs`, `runs.rs`, `film.rs`, `live.rs`, `view.rs`, `pick.rs`, `number.rs`, `draw.rs`, `scene.rs`, `timeline.rs`, `player.rs`, `export.rs` the window · `src/usage.rs` CPU, GPU and memory use · `src/console.rs`, `log.rs` the developer console · `src/update.rs`, `news.rs` updates · `src/store.rs` runs and queue · `src/checks.rs` the checks above · `assets` material and bullet library.

## Credits

This project stands on published work by others: the material point method of Hu, Jiang and their co-authors, the material models of Johnson, Cook and Holmquist, material constants and ballistic tests from many research groups, and X-ray data from NIST.
**[CREDITS.md](CREDITS.md)** lists every source and what it was used for. Software libraries and their licenses are in [THIRD-PARTY.txt](THIRD-PARTY.txt).

## License

[MIT](LICENSE). You may use, change and share it, also commercially, as long as you keep the copyright notice. It comes without any warranty.
The libraries listed in [THIRD-PARTY.txt](THIRD-PARTY.txt) keep their own licenses.
