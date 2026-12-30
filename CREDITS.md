# Credits

Ballistics Lab builds on published science and open-source software. The solver code was written for this project; the methods, material constants and test results below are other people's work.
None of these authors or organizations are connected with this project or endorse it.

## Simulation methods

| Used for | Source |
|---|---|
| Moving least squares material point method, the core of the solver | Y. Hu, Y. Fang, Z. Ge, Z. Qu, Y. Zhu, A. Pradhana, C. Jiang, "A Moving Least Squares Material Point Method with Displacement Discontinuity and Two-Way Rigid Body Coupling", ACM Transactions on Graphics 37(4), 2018. [doi:10.1145/3197517.3201293](https://doi.org/10.1145/3197517.3201293) |
| Particle-grid transfer that keeps rotation (APIC) | C. Jiang, C. Schroeder, A. Selle, J. Teran, A. Stomakhin, "The Affine Particle-In-Cell Method", ACM Transactions on Graphics 34(4), 2015. [doi:10.1145/2766996](https://doi.org/10.1145/2766996) |
| Ideas for running it fast on a GPU: sparse blocks, sorted particles | M. Gao, X. Wang, K. Wu, A. Pradhana, E. Sifakis, C. Yuksel, C. Jiang, "GPU Optimization of Material Point Methods", ACM Transactions on Graphics 37(6), 2018. [doi:10.1145/3272127.3275044](https://doi.org/10.1145/3272127.3275044) |
| Strength and fracture of metals | G. R. Johnson, W. H. Cook, "A Constitutive Model and Data for Metals Subjected to Large Strains, High Strain Rates and High Temperatures", 7th International Symposium on Ballistics, 1983; and "Fracture Characteristics of Three Metals Subjected to Various Strains, Strain Rates, Temperatures and Pressures", Engineering Fracture Mechanics 21, 31-48, 1985. [doi:10.1016/0013-7944(85)90052-9](https://doi.org/10.1016/0013-7944(85)90052-9) |
| Ceramics and glass (JH-2) | G. R. Johnson, T. J. Holmquist, "An Improved Computational Constitutive Model for Brittle Materials", AIP Conference Proceedings 309, 981-984, 1994. [doi:10.1063/1.46199](https://doi.org/10.1063/1.46199) |

An early version of the solver was written with [NVIDIA Warp](https://github.com/NVIDIA/warp). It is not part of the current program.

## Material constants

| Material | Source |
|---|---|
| AR500 (Armox 500T set) | M. A. Iqbal, K. Senthil, P. Sharma, N. K. Gupta, International Journal of Impact Engineering 96, 146-164, 2016. [doi:10.1016/j.ijimpeng.2016.05.017](https://doi.org/10.1016/j.ijimpeng.2016.05.017) |
| Weldox 460E | T. Børvik, O. S. Hopperstad, T. Berstad, M. Langseth, European Journal of Mechanics A/Solids 20, 685-712, 2001. [doi:10.1016/S0997-7538(01)01157-3](https://doi.org/10.1016/S0997-7538(01)01157-3) |
| Aluminum 7075-T6 | N. S. Brar, V. S. Joshi, B. W. Harris, AIP Conference Proceedings 1195, 945-948, 2009. [doi:10.1063/1.3295300](https://doi.org/10.1063/1.3295300) |
| Aluminum 7075-T651 (Jung 2019) | Jung, Lee, Hong, Materials 12(17), 2736, 2019. [PMC6747804](https://pmc.ncbi.nlm.nih.gov/articles/PMC6747804) |
| Aluminum 5083-H116 | A. H. Clausen, T. Børvik, O. S. Hopperstad, A. Benallal, Materials Science and Engineering A 364, 260-272, 2004. [doi:10.1016/j.msea.2003.08.027](https://doi.org/10.1016/j.msea.2003.08.027) |
| 4130 and 4340 steel, titanium Grade 5, aluminum 2024, copper, brass, tungsten alloy | G. R. Johnson, W. H. Cook, 1983 and 1985, as above; 4130 is the 4340 set scaled to its handbook yield |
| Rolled homogeneous armor | H. W. Meyer, D. S. Kleponis, "An Analysis of Parameters for the Johnson-Cook Strength Model for 2-in-Thick Rolled Homogeneous Armor", ARL-TR-2528, 2001. [ADA392414](https://apps.dtic.mil/sti/pdfs/ADA392414.pdf) |
| Bullet jacket and hardened lead | T. Børvik, S. Dey, A. H. Clausen, International Journal of Impact Engineering 36, 948-964, 2009. [doi:10.1016/j.ijimpeng.2008.12.003](https://doi.org/10.1016/j.ijimpeng.2008.12.003) |
| Titanium Grade 2 | Yu, Fan, Zhu, Materials 13(17), 3886, 2020 |
| Inconel 718 | Set used in Materials 11(4), 461, 2018 |
| Magnesium AZ31B, strength | [arXiv:2510.09703](https://arxiv.org/abs/2510.09703) |
| UHMWPE laminate, stiffness | Bian, Dai, Lv, Huang, Wu, Zhang, Polymers 16(21), 2985, 2024. [doi:10.3390/polym16212985](https://doi.org/10.3390/polym16212985) |
| Alumina, silicon carbide, aluminum nitride | D. S. Cronin, K. Bui, C. Kaufmann, G. McIntosh, T. Berstad, "Implementation and Validation of the Johnson-Holmquist Ceramic Material Model in LS-DYNA", 4th European LS-DYNA Users Conference, 2003. [PDF](https://www.dynalook.com/european-conf-2003/implementation-and-validation-of-the-johnson.pdf) |
| Boron carbide | G. R. Johnson, T. J. Holmquist, Journal of Applied Physics 85, 8060-8073, 1999. [doi:10.1063/1.370643](https://doi.org/10.1063/1.370643) |
| Glass | T. J. Holmquist and others, "High Strain Rate Properties and Constitutive Modeling of Glass", 1995. [doi:10.2172/41367](https://doi.org/10.2172/41367) |
| X-ray absorption | J. H. Hubbell, S. M. Seltzer, NIST Standard Reference Database 126, NISTIR 5632. [doi:10.18434/T4D01F](https://doi.org/10.18434/T4D01F) |

Some sets were adjusted, combined or quoted from memory, and materials not listed here use handbook values or estimates. The app shows the source and status of every material under **Materials**, **Edit**.
Mistakes in using these constants are this project's, not the authors'.

## Tests the model is compared with

| Test | Source |
|---|---|
| Speed limit of 12 mm Weldox 460E | Børvik et al. 2001, as above |
| Speed limits of 7075-T651 | Jung, Lee, Hong 2019, as above |
| Speed limits of 10 and 20 mm UHMWPE | L. H. Nguyen, S. Ryan, S. J. Cimpoeru, A. P. Mouritz, A. C. Orifici, International Journal of Impact Engineering 75, 174-183, 2015. [doi:10.1016/j.ijimpeng.2014.07.008](https://doi.org/10.1016/j.ijimpeng.2014.07.008) |
| Speed limit of 4.1 mm UHMWPE | Bian et al. 2024, as above |
| 9 mm on 2 mm steel | [doi:10.1515/mt-2022-0035](https://www.degruyterbrill.com/document/doi/10.1515/mt-2022-0035/pdf) |
| Bulge of UHMWPE | Zhu et al., [Polymers 16(10), 1427, 2024](https://www.mdpi.com/2073-4360/16/10/1427); US Army Research Laboratory, [Hybridized Thermoplastic Laminates](https://www.govinfo.gov/content/pkg/GOVPUB-D101-PURL-gpo56808/pdf/GOVPUB-D101-PURL-gpo56808.pdf) |

## Software

The window uses [egui](https://github.com/emilk/egui), the solver uses the NVIDIA CUDA runtime and [CUB](https://github.com/NVIDIA/cccl), and recordings are compressed with [Zstandard](https://github.com/facebook/zstd).
These and all other libraries, with their licenses, are in [THIRD-PARTY.txt](THIRD-PARTY.txt).
