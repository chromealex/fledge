# Sizes: gzip, PNG and JPEG

What `python3 bench/untuned/bench.py size` printed on 19 December 2026 (Apple M3 Ultra, macOS 15.6, main at 4842bec1,
with the PNG writer of adc90f41). Sizes do not depend on the load of the machine. Every file was read back by another
program: gzip and PNG gave the input again (PHP's GD keeps 7 bits of alpha), JPEG the PSNR in its tables. The inputs
and the meaning of "held back" are in [README.md](README.md). 🟢 smallest, 🔴 largest, within 0.5% a tie.

Fledge, C, Python, Node.js and Ruby pack with zlib here, with the same settings, so their gzip sizes are equal. PHP's
gzencode uses the same zlib with memory level 9 instead of 8; Rust's flate2 does not use zlib but a port to Rust.

## PNG in short

Opaque pictures are there twice. In the first table all get the same RGBA data and their defaults; in the second the
others get RGB, as somebody who knows that the picture is opaque would do. Only the second one has marks. Fledge gets
RGBA both times: it sees by itself that a picture is opaque and writes RGB.

Fledge's size against each of the others, all given what suits them (geometric means; + is larger, so Fledge loses):

| | Pillow | PHP (GD) | Rust (image) | stb |
|---|---:|---:|---:|---:|
| photos of macOS, unseen: 21 of 512x512 | +0.6% | +1.8% | -7.6% | -24.6% |
| photos of macOS, unseen: 10 larger ones | +6.6% | +4.6% | -12.9% | -19.1% |
| Kodak, 16 pictures held back until c522784c | +3.7% | +3.4% | -6.3% | -23.6% |
| Kodak, 8 pictures tuned on | +3.6% | +3.3% | -7.5% | -23.5% |
| generated, held back: 5 large | +15.5% | +22.6% | -74.9% | -35.2% |
| generated, held back: 5 small | +1.3% | -1.9% | -67.4% | -25.5% |
| generated, tuned on: 5 large | +29.9% | +42.9% | -79.9% | -27.8% |
| generated, tuned on: 5 small | -7.5% | -10.5% | -66.8% | -25.7% |
| generated, with transparency: 1 large | +20.6% | +15.6% | -59.3% | -7.2% |
| generated, with transparency: 1 small | +12.2% | +0.7% | -53.4% | -18.4% |

So Pillow and PHP write smaller files than Fledge on most pictures, above all on large ones with flat areas. Against
the best other program on the 31 unseen photos Fledge loses 25 times, ties 4 times and wins twice. With the same RGBA
data for all it would write smaller files than Pillow and PHP on photos (the first tables).

The Kodak pictures were no longer unseen for this writer: the first version of this page showed that Fledge lost on
them, RGB output was made because of that, and its author measured it on them. The photos of macOS were chosen later, by
a rule set before the first measurement, and nobody who tunes has seen them. They are Apple's files, so they are not
here; they come from HEIC files, so a lossy codec has smoothed them. Their single rows follow when the writer is final.

For further tuning only the pictures in the tables "given to those who tuned" may be used: the six generated kinds
and Kodak 01, 04, 07, 10, 13, 16, 19 and 22. None of the 31 photos of macOS, and not the tables "held back".

### gzip level 6, ours: bytes

| | fledge --release | rust | c | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| base64-large (4,052,632 bytes) | 3082758 | 3092135 | 3082758 | 3082758 | 3079710 | 3082758 | 3082758 |
| base64-small (2,000 bytes) | 1556 | 1556 | 1556 | 1556 | 1556 | 1556 | 1556 |
| dna-large (4,000,000 bytes) | 1170236 | 1170303 | 1170236 | 1170236 | 1169541 | 1170236 | 1170236 |
| dna-small (2,000 bytes) | 705 | 705 | 705 | 705 | 705 | 705 | 705 |
| docs-large (529,127 bytes) | 159068 | 158996 | 159068 | 159068 | 159222 | 159068 | 159068 |
| docs-small (2,000 bytes) | 834 | 834 | 834 | 834 | 834 | 834 | 834 |
| random-large (4,000,000 bytes) | 4001243 | 4000653 | 4001243 | 4001243 | 4000633 | 4001243 | 4001243 |
| random-small (2,000 bytes) | 2023 | 2023 | 2023 | 2023 | 2023 | 2023 | 2023 |
| records-large (4,000,000 bytes) | 2721517 | 2715742 | 2721517 | 2721517 | 2719817 | 2721517 | 2721517 |
| records-small (2,000 bytes) | 1467 | 1467 | 1467 | 1467 | 1467 | 1467 | 1467 |
| source-large (3,312,846 bytes) | 740214 | 739604 | 740214 | 740214 | 742073 | 740214 | 740214 |
| source-small (2,000 bytes) | 799 | 799 | 799 | 799 | 799 | 799 | 799 |
| zeros-large (4,000,000 bytes) | 3910 | 3910 | 3910 | 3910 | 3910 | 3910 | 3910 |
| zeros-small (2,000 bytes) | 🟢 **35** | 🔴 37 | 🟢 **35** | 🟢 **35** | 🟢 **35** | 🟢 **35** | 🟢 **35** |

### gzip level 6, Canterbury: bytes

| | fledge --release | rust | c | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| alice29.txt (152,089 bytes) | 54416 | 54458 | 54416 | 54416 | 54426 | 54416 | 54416 |
| asyoulik.txt (125,179 bytes) | 48909 | 48985 | 48909 | 48909 | 48949 | 48909 | 48909 |
| cp.html (24,603 bytes) | 7973 | 7970 | 7973 | 7973 | 7973 | 7973 | 7973 |
| fields.c (11,150 bytes) | 3134 | 3133 | 3134 | 3134 | 3134 | 3134 | 3134 |
| grammar.lsp (3,721 bytes) | 1234 | 1234 | 1234 | 1234 | 1234 | 1234 | 1234 |
| kennedy.xls (1,029,744 bytes) | 🟢 **204004** | 205288 | 🟢 **204004** | 🟢 **204004** | 🔴 211797 | 🟢 **204004** | 🟢 **204004** |
| lcet10.txt (426,754 bytes) | 144916 | 144926 | 144916 | 144916 | 144904 | 144916 | 144916 |
| plrabn12.txt (481,861 bytes) | 195273 | 195435 | 195273 | 195273 | 195220 | 195273 | 195273 |
| ptt5 (513,216 bytes) | 56477 | 🟢 **55990** | 56477 | 56477 | 🔴 56836 | 56477 | 56477 |
| sum (38,240 bytes) | 13002 | 13014 | 13002 | 13002 | 12984 | 13002 | 13002 |
| xargs.1 (4,227 bytes) | 1748 | 1748 | 1748 | 1748 | 1748 | 1748 | 1748 |

### gzip level 6, Silesia: bytes

| | fledge --release | rust | c | python | php | node | ruby |
|---|---:|---:|---:|---:|---:|---:|---:|
| dickens (10,192,446 bytes) | 3871646 | 3872892 | 3871646 | 3871646 | 3869102 | 3871646 | 3871646 |
| mozilla (51,220,480 bytes) | 🟢 **19089136** | 🟢 **19179185** | 🟢 **19089136** | 🟢 **19089136** | 🔴 19194252 | 🟢 **19089136** | 🟢 **19089136** |
| mr (9,970,564 bytes) | 3675953 | 3683574 | 3675953 | 3675953 | 3690252 | 3675953 | 3675953 |
| nci (33,553,445 bytes) | 🔴 3200200 | 🟢 **3123439** | 🔴 3200200 | 🔴 3200200 | 🔴 3212357 | 🔴 3200200 | 🔴 3200200 |
| ooffice (6,152,192 bytes) | 3097306 | 3095723 | 3097306 | 3097306 | 3100484 | 3097306 | 3097306 |
| osdb (10,085,684 bytes) | 3695182 | 3686134 | 3695182 | 3695182 | 3690655 | 3695182 | 3695182 |
| reymont (6,627,202 bytes) | 1860883 | 1858121 | 1860883 | 1860883 | 1867045 | 1860883 | 1860883 |
| samba (21,606,400 bytes) | 5451417 | 5437574 | 5451417 | 5451417 | 5464667 | 5451417 | 5451417 |
| sao (7,251,944 bytes) | 5331811 | 5330114 | 5331811 | 5331811 | 5332912 | 5331811 | 5331811 |
| webster (41,458,703 bytes) | 🟢 **12213959** | 🟢 **12158332** | 🟢 **12213959** | 🟢 **12213959** | 🔴 12219759 | 🟢 **12213959** | 🟢 **12213959** |
| x-ray (8,474,240 bytes) | 🔴 6045129 | 🟢 **5997526** | 🔴 6045129 | 🔴 6045129 | 🔴 6037785 | 🔴 6045129 | 🔴 6045129 |
| xml (5,345,280 bytes) | 688009 | 🟢 **676297** | 688009 | 688009 | 🔴 694229 | 688009 | 688009 |

### PNG, given to those who tuned, opaque, all given the same RGBA data: bytes

| | fledge --release | rust | c | python | php |
|---|---:|---:|---:|---:|---:|
| diagram-large | 51419 | 124278 | 94899 | 29386 | 30547 |
| diagram-small | 489 | 963 | 764 | 623 | 649 |
| gradient-large | 57895 | 440513 | 102809 | 60839 | 38524 |
| gradient-small | 735 | 10986 | 840 | 659 | 635 |
| interface-large | 144171 | 724650 | 190063 | 94806 | 97567 |
| interface-small | 328 | 693 | 636 | 476 | 510 |
| photo-large | 2713200 | 4233907 | 4389870 | 3009827 | 2865341 |
| photo-small | 16263 | 21223 | 23408 | 16421 | 16830 |
| tiles-large | 146359 | 4573134 | 272153 | 175873 | 167575 |
| tiles-small | 4124 | 22242 | 6039 | 4278 | 5195 |
| kodim01 | 810297 | 984819 | 1072170 | 784228 | 853342 |
| kodim04 | 663687 | 796132 | 1013706 | 718328 | 718739 |
| kodim07 | 602251 | 710717 | 905168 | 645076 | 641358 |
| kodim10 | 627750 | 761655 | 944960 | 661057 | 659373 |
| kodim13 | 899545 | 1131657 | 1208823 | 907335 | 992510 |
| kodim16 | 617334 | 769433 | 890392 | 616786 | 635351 |
| kodim19 | 685799 | 844932 | 1034974 | 733691 | 747086 |
| kodim22 | 709191 | 859511 | 1109262 | 791825 | 789477 |

### PNG, given to those who tuned, opaque, the others given RGB: bytes

| | fledge --release | rust | c | python | php | Fledge against the best other |
|---|---:|---:|---:|---:|---:|---:|
| diagram-large | 51419 | 🔴 110654 | 75393 | 🟢 **25849** | 26389 | loses: +99% python |
| diagram-small | 🟢 **489** | 🔴 920 | 693 | 591 | 624 | wins: -17% python |
| gradient-large | 57895 | 🔴 439734 | 79363 | 45097 | 🟢 **30586** | loses: +89% php |
| gradient-small | 735 | 🔴 8682 | 776 | 🟢 **629** | 640 | loses: +17% python |
| interface-large | 144171 | 🔴 684968 | 170449 | 🟢 **87530** | 90380 | loses: +65% python |
| interface-small | 🟢 **328** | 🔴 654 | 544 | 441 | 474 | wins: -26% python |
| photo-large | 🟢 **2713200** | 3752981 | 🔴 4061161 | 2803813 | 🟢 **2726054** | a tie with php |
| photo-small | 16263 | 18446 | 🔴 21133 | 🟢 **15386** | 🟢 **15394** | loses: +6% python |
| tiles-large | 146359 | 🔴 4178983 | 209242 | 161075 | 🟢 **143596** | loses: +2% php |
| tiles-small | 🟢 **4124** | 🔴 20317 | 5641 | 4634 | 4736 | wins: -11% python |
| kodim01 | 810297 | 889703 | 🔴 971604 | 🟢 **753927** | 783062 | loses: +7% python |
| kodim04 | 663687 | 699837 | 🔴 902181 | 651228 | 🟢 **640879** | loses: +4% php |
| kodim07 | 602251 | 620116 | 🔴 801162 | 581489 | 🟢 **573982** | loses: +5% php |
| kodim10 | 627750 | 666854 | 🔴 850199 | 602278 | 🟢 **598510** | loses: +5% php |
| kodim13 | 899545 | 1034143 | 🔴 1077126 | 🟢 **872601** | 892771 | loses: +3% python |
| kodim16 | 617334 | 674920 | 🔴 805399 | 🟢 **574998** | 581053 | loses: +7% python |
| kodim19 | 685799 | 746127 | 🔴 925578 | 🟢 **675250** | 🟢 **674233** | loses: +2% php |
| kodim22 | 709191 | 761773 | 🔴 979579 | 712917 | 🟢 **703575** | loses: +0.8% php |

### PNG, given to those who tuned, with transparency: bytes

| | fledge --release | rust | c | python | php | Fledge against the best other |
|---|---:|---:|---:|---:|---:|---:|
| sprites-large | 525019 | 🔴 1288426 | 565769 | 🟢 **435319** | 453992 | loses: +21% python |
| sprites-small | 1347 | 🔴 2892 | 1651 | 🟢 **1201** | 1337 | loses: +12% python |

### PNG, held back from them, opaque, all given the same RGBA data: bytes

| | fledge --release | rust | c | python | php |
|---|---:|---:|---:|---:|---:|
| dither-large | 41680 | 2323206 | 117023 | 63338 | 38469 |
| dither-small | 568 | 12466 | 686 | 531 | 520 |
| heatmap-large | 116984 | 180807 | 185564 | 99087 | 104571 |
| heatmap-small | 705 | 1224 | 1011 | 759 | 791 |
| night-large | 3685139 | 4685567 | 6694696 | 4634857 | 4328429 |
| night-small | 17662 | 22519 | 32690 | 22208 | 20872 |
| scan-large | 1519678 | 3974911 | 2582434 | 1520063 | 1650796 |
| scan-small | 7331 | 19508 | 13223 | 8270 | 9245 |
| terminal-large | 144316 | 885913 | 204060 | 97578 | 100123 |
| terminal-small | 475 | 1703 | 718 | 481 | 510 |
| kodim02 | 634855 | 758922 | 989453 | 693048 | 694541 |
| kodim03 | 577604 | 687487 | 870666 | 602602 | 612898 |
| kodim05 | 826413 | 987093 | 1158837 | 867878 | 899162 |
| kodim06 | 715019 | 876820 | 966241 | 694676 | 730262 |
| kodim08 | 806848 | 962983 | 1121833 | 836480 | 866419 |
| kodim09 | 618722 | 762350 | 930797 | 641917 | 644139 |
| kodim11 | 678002 | 822852 | 952604 | 687252 | 703698 |
| kodim12 | 605054 | 732226 | 910875 | 635347 | 634946 |
| kodim14 | 767166 | 923129 | 1091289 | 793306 | 815705 |
| kodim15 | 644516 | 753260 | 957844 | 684363 | 687405 |
| kodim17 | 652586 | 788831 | 974674 | 689623 | 694049 |
| kodim18 | 789730 | 958071 | 1179172 | 866515 | 874100 |
| kodim20 | 525128 | 660598 | 794877 | 557396 | 565622 |
| kodim21 | 698316 | 865678 | 1029797 | 724588 | 756746 |
| kodim23 | 569769 | 694360 | 925941 | 641463 | 630032 |
| kodim24 | 731971 | 853939 | 1035344 | 768224 | 787137 |

### PNG, held back from them, opaque, the others given RGB: bytes

| | fledge --release | rust | c | python | php | Fledge against the best other |
|---|---:|---:|---:|---:|---:|---:|
| dither-large | 41680 | 🔴 1919891 | 78611 | 42349 | 🟢 **27156** | loses: +53% php |
| dither-small | 568 | 🔴 10267 | 524 | 🟢 **458** | 475 | loses: +24% python |
| heatmap-large | 116984 | 🔴 169011 | 165412 | 🟢 **89460** | 94696 | loses: +31% python |
| heatmap-small | 🟢 **705** | 🔴 1172 | 918 | 722 | 749 | wins: -2% python |
| night-large | 🟢 **3685139** | 4204069 | 🔴 5730727 | 3870448 | 🟢 **3700374** | a tie with php |
| night-small | 🟢 **17662** | 20099 | 🔴 27508 | 18414 | 🟢 **17740** | a tie with php |
| scan-large | 1519678 | 🔴 3513258 | 2502817 | 🟢 **1455457** | 1628578 | loses: +4% python |
| scan-small | 🟢 **7331** | 🔴 17285 | 12844 | 8323 | 8872 | wins: -12% python |
| terminal-large | 144316 | 🔴 832982 | 185339 | 🟢 **89788** | 91924 | loses: +61% python |
| terminal-small | 475 | 🔴 1605 | 631 | 🟢 **455** | 483 | loses: +4% python |
| kodim02 | 634855 | 663722 | 🔴 882502 | 629429 | 🟢 **621480** | loses: +2% php |
| kodim03 | 577604 | 595581 | 🔴 770992 | 🟢 **551636** | 🟢 **549678** | loses: +5% php |
| kodim05 | 826413 | 890226 | 🔴 1012908 | 🟢 **802262** | 810365 | loses: +3% python |
| kodim06 | 715019 | 782730 | 🔴 875883 | 🟢 **655035** | 673735 | loses: +9% python |
| kodim08 | 806848 | 867410 | 🔴 1000098 | 🟢 **773497** | 791699 | loses: +4% python |
| kodim09 | 618722 | 665789 | 🔴 843190 | 🟢 **587092** | 🟢 **587852** | loses: +5% python |
| kodim11 | 678002 | 731187 | 🔴 856701 | 🟢 **632921** | 643049 | loses: +7% python |
| kodim12 | 605054 | 637131 | 🔴 816692 | 580778 | 🟢 **575315** | loses: +5% php |
| kodim14 | 767166 | 826498 | 🔴 969524 | 🟢 **729338** | 742601 | loses: +5% python |
| kodim15 | 644516 | 661040 | 🔴 853058 | 621734 | 🟢 **618388** | loses: +4% php |
| kodim17 | 652586 | 692476 | 🔴 869927 | 🟢 **630911** | 🟢 **628371** | loses: +4% php |
| kodim18 | 789730 | 858999 | 🔴 1035727 | 🟢 **785425** | 🟢 **782102** | loses: +1.0% php |
| kodim20 | 525128 | 576681 | 🔴 709294 | 🟢 **511488** | 🟢 **511744** | loses: +3% python |
| kodim21 | 698316 | 767648 | 🔴 920129 | 🟢 **677585** | 683237 | loses: +3% python |
| kodim23 | 569769 | 598913 | 🔴 824064 | 576661 | 🟢 **562295** | loses: +1% php |
| kodim24 | 731971 | 763453 | 🔴 908029 | 🟢 **705561** | 710944 | loses: +4% python |

### JPEG at quality 91, 4:4:4, given to those who tuned: bytes

| | fledge --release | rust | c | python | php |
|---|---:|---:|---:|---:|---:|
| diagram-large | 🔴 242500 | 🟢 **238751** | 🔴 242500 | 🔴 242540 | 🔴 242601 |
| diagram-small | 🟢 **3980** | 4004 | 🟢 **3980** | 4011 | 🔴 4072 |
| gradient-large | 🟢 **109304** | 115401 | 🟢 **109304** | 🔴 126451 | 🔴 126512 |
| gradient-small | 🟢 **2121** | 🟢 **2117** | 🟢 **2121** | 2161 | 🔴 2222 |
| interface-large | 🟢 **716194** | 🟢 **712872** | 🟢 **716194** | 🔴 717058 | 🔴 717119 |
| interface-small | 🟢 **2409** | 🟢 **2420** | 🟢 **2409** | 2424 | 🔴 2485 |
| photo-large | 502199 | 🟢 **489889** | 502199 | 🔴 508313 | 🔴 508374 |
| photo-small | 2989 | 🟢 **2932** | 2989 | 3054 | 🔴 3115 |
| sprites-large | 🟢 **680719** | 🟢 **678458** | 🟢 **680645** | 🔴 682592 | 🔴 682653 |
| sprites-small | 🟢 **2691** | 🟢 **2698** | 🟢 **2691** | 2705 | 🔴 2766 |
| tiles-large | 1102804 | 🟢 **1094118** | 1102804 | 🔴 1112613 | 🔴 1112674 |
| tiles-small | 5901 | 🟢 **5868** | 5901 | 5959 | 🔴 6020 |
| kodim01 | 183421 | 🟢 **181622** | 183420 | 🔴 184618 | 🔴 184679 |
| kodim04 | 130458 | 🟢 **128439** | 130475 | 🔴 131781 | 🔴 131842 |
| kodim07 | 116884 | 🟢 **115216** | 116884 | 🔴 118342 | 🔴 118403 |
| kodim10 | 117283 | 🟢 **115120** | 117283 | 🔴 118851 | 🔴 118912 |
| kodim13 | 🔴 227423 | 🟢 **225376** | 🔴 227423 | 🔴 228305 | 🔴 228366 |
| kodim16 | 119844 | 🟢 **117991** | 119844 | 🔴 121376 | 🔴 121437 |
| kodim19 | 141497 | 🟢 **139232** | 141497 | 🔴 142953 | 🔴 143014 |
| kodim22 | 155756 | 🟢 **153509** | 155756 | 🔴 157075 | 🔴 157136 |

### JPEG at quality 91, 4:4:4, given to those who tuned: PSNR in dB, higher is better

| | fledge --release | rust | c | python | php |
|---|---:|---:|---:|---:|---:|
| diagram-large | 50.1 | 50.0 | 50.1 | 50.0 | 50.0 |
| diagram-small | 45.3 | 45.2 | 45.3 | 45.2 | 45.2 |
| gradient-large | 51.1 | 51.0 | 51.1 | 51.0 | 51.0 |
| gradient-small | 🟢 **49.7** | 🔴 49.1 | 🟢 **49.7** | 🟢 **49.5** | 🟢 **49.5** |
| interface-large | 41.7 | 41.6 | 41.7 | 41.6 | 41.6 |
| interface-small | 44.0 | 44.1 | 44.0 | 44.1 | 44.1 |
| photo-large | 38.1 | 38.0 | 38.1 | 38.1 | 38.1 |
| photo-small | 38.4 | 38.4 | 38.4 | 38.4 | 38.4 |
| sprites-large | 38.6 | 38.6 | 38.6 | 38.6 | 38.6 |
| sprites-small | 40.1 | 40.0 | 40.1 | 40.1 | 40.1 |
| tiles-large | 35.1 | 35.1 | 35.1 | 35.0 | 35.0 |
| tiles-small | 35.1 | 35.1 | 35.1 | 35.0 | 35.0 |
| kodim01 | 38.1 | 38.0 | 38.1 | 38.1 | 38.1 |
| kodim04 | 40.2 | 40.0 | 40.2 | 40.1 | 40.1 |
| kodim07 | 41.6 | 41.4 | 41.6 | 41.5 | 41.5 |
| kodim10 | 40.9 | 40.8 | 40.9 | 40.8 | 40.8 |
| kodim13 | 36.8 | 36.8 | 36.8 | 36.8 | 36.8 |
| kodim16 | 40.5 | 40.4 | 40.5 | 40.4 | 40.4 |
| kodim19 | 39.5 | 39.4 | 39.5 | 39.4 | 39.4 |
| kodim22 | 39.1 | 39.0 | 39.1 | 39.0 | 39.0 |

### JPEG at quality 91, 4:4:4, held back from them: bytes

| | fledge --release | rust | c | python | php |
|---|---:|---:|---:|---:|---:|
| dither-large | 1544708 | 1542662 | 1544708 | 1541777 | 1541838 |
| dither-small | 🟢 **7023** | 🟢 **7031** | 🟢 **7023** | 🟢 **7043** | 🔴 7104 |
| heatmap-large | 528925 | 🟢 **519904** | 528884 | 🔴 535358 | 🔴 535419 |
| heatmap-small | 🟢 **3005** | 🟢 **2998** | 🟢 **3005** | 3065 | 🔴 3126 |
| night-large | 742230 | 🟢 **734227** | 742247 | 🔴 757603 | 🔴 757664 |
| night-small | 🟢 **3983** | 🟢 **3982** | 🟢 **3983** | 4105 | 🔴 4166 |
| scan-large | 🔴 1018370 | 🟢 **1013084** | 🔴 1018422 | 🔴 1020409 | 🔴 1020470 |
| scan-small | 🟢 **5108** | 🟢 **5102** | 🟢 **5112** | 5142 | 🔴 5203 |
| terminal-large | 877671 | 878017 | 877671 | 879980 | 880041 |
| terminal-small | 🟢 **2013** | 2030 | 🟢 **2013** | 2027 | 🔴 2088 |
| kodim02 | 132879 | 🟢 **130783** | 132865 | 🔴 134297 | 🔴 134358 |
| kodim03 | 98885 | 🟢 **97462** | 98885 | 🔴 100738 | 🔴 100799 |
| kodim05 | 🔴 203348 | 🟢 **201454** | 🔴 203348 | 🔴 204268 | 🔴 204329 |
| kodim06 | 151137 | 🟢 **149417** | 151137 | 🔴 152425 | 🔴 152486 |
| kodim08 | 🔴 202863 | 🟢 **200720** | 🔴 202863 | 🔴 203739 | 🔴 203800 |
| kodim09 | 107888 | 🟢 **105540** | 107904 | 🔴 109580 | 🔴 109641 |
| kodim11 | 145253 | 🟢 **143253** | 145253 | 🔴 146312 | 🔴 146373 |
| kodim12 | 107448 | 🟢 **105656** | 107448 | 🔴 109099 | 🔴 109160 |
| kodim14 | 176971 | 🟢 **175388** | 176961 | 🔴 178242 | 🔴 178303 |
| kodim15 | 120122 | 🟢 **118263** | 120122 | 🔴 121629 | 🔴 121690 |
| kodim17 | 122857 | 🟢 **120862** | 122819 | 🔴 124632 | 🔴 124693 |
| kodim18 | 181460 | 🟢 **179307** | 181420 | 🔴 182531 | 🔴 182592 |
| kodim20 | 101054 | 🟢 **100046** | 101057 | 🔴 102723 | 🔴 102784 |
| kodim21 | 144071 | 🟢 **141740** | 144094 | 🔴 145488 | 🔴 145549 |
| kodim23 | 104225 | 🟢 **102005** | 104225 | 🔴 105967 | 🔴 106028 |
| kodim24 | 171380 | 🟢 **169596** | 171381 | 🔴 172404 | 🔴 172465 |

### JPEG at quality 91, 4:4:4, held back from them: PSNR in dB, higher is better

| | fledge --release | rust | c | python | php |
|---|---:|---:|---:|---:|---:|
| dither-large | 44.1 | 44.1 | 44.1 | 44.1 | 44.1 |
| dither-small | 44.4 | 44.6 | 44.4 | 44.5 | 44.5 |
| heatmap-large | 41.3 | 41.2 | 41.3 | 41.1 | 41.1 |
| heatmap-small | 41.6 | 41.5 | 41.6 | 41.4 | 41.4 |
| night-large | 33.1 | 33.0 | 33.1 | 33.0 | 33.0 |
| night-small | 33.3 | 33.3 | 33.3 | 33.3 | 33.3 |
| scan-large | 38.4 | 38.4 | 38.4 | 38.4 | 38.4 |
| scan-small | 38.8 | 38.8 | 38.8 | 38.8 | 38.8 |
| terminal-large | 36.4 | 36.4 | 36.4 | 36.4 | 36.4 |
| terminal-small | 🔴 41.8 | 🟢 **42.1** | 🔴 41.8 | 🟢 **42.1** | 🟢 **42.1** |
| kodim02 | 🟢 **39.9** | 🔴 39.7 | 🟢 **39.9** | 🟢 **39.8** | 🟢 **39.8** |
| kodim03 | 41.8 | 41.6 | 41.8 | 41.7 | 41.7 |
| kodim05 | 38.4 | 38.3 | 38.4 | 38.3 | 38.3 |
| kodim06 | 39.1 | 39.0 | 39.1 | 39.1 | 39.1 |
| kodim08 | 37.8 | 37.8 | 37.8 | 37.8 | 37.8 |
| kodim09 | 40.9 | 40.8 | 40.9 | 40.9 | 40.9 |
| kodim11 | 39.5 | 39.4 | 39.5 | 39.5 | 39.5 |
| kodim12 | 41.1 | 41.0 | 41.1 | 41.0 | 41.0 |
| kodim14 | 38.4 | 38.3 | 38.4 | 38.4 | 38.4 |
| kodim15 | 40.3 | 40.2 | 40.3 | 40.2 | 40.2 |
| kodim17 | 40.5 | 40.4 | 40.5 | 40.4 | 40.4 |
| kodim18 | 38.2 | 38.2 | 38.2 | 38.2 | 38.2 |
| kodim20 | 40.5 | 40.4 | 40.5 | 40.4 | 40.4 |
| kodim21 | 39.2 | 39.1 | 39.2 | 39.1 | 39.1 |
| kodim23 | 41.9 | 41.8 | 41.9 | 41.9 | 41.9 |
| kodim24 | 38.4 | 38.3 | 38.4 | 38.4 | 38.4 |
