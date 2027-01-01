//! Researched per-car paint palettes plus the generic fallback palette.
//!
//! Every recolorable catalog car has a curated palette ordered by researched
//! popularity; the first entry is the car's primary palette colour, not
//! necessarily its catalog default paint index (the web UI chooses the default
//! per car). Cars without a curated palette keep the shared generic list so
//! existing factory-livery and telemetry names stay unchanged.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PaintColor {
    pub(crate) name: &'static str,
    pub(crate) color: [f32; 3],
}

const fn paint(name: &'static str, color: [f32; 3]) -> PaintColor {
    PaintColor { name, color }
}

/// Shared fallback palette for unknown, non-catalog, or non-recolorable cars.
pub(crate) const FALLBACK_PALETTE: &[PaintColor] = &[
    paint("Red", [0.78, 0.08, 0.06]),
    paint("Blue", [0.08, 0.22, 0.72]),
    paint("Yellow", [0.86, 0.62, 0.07]),
    paint("Green", [0.08, 0.42, 0.18]),
    paint("Orange", [0.88, 0.34, 0.04]),
    paint("Black", [0.025, 0.025, 0.03]),
    paint("White", [0.86, 0.86, 0.83]),
    paint("Pink", [0.88, 0.18, 0.48]),
    paint("Navy", [0.02, 0.07, 0.22]),
    paint("Cyan", [0.02, 0.56, 0.55]),
];

const RX7_PALETTE: &[PaintColor] = &[
    paint("Vintage Red", [0.72, 0.09, 0.10]),
    paint("Montego Blue Mica", [0.05, 0.30, 0.26]),
    paint("Innocent Blue Mica", [0.07, 0.25, 0.58]),
    paint("Brilliant Black", [0.06, 0.055, 0.06]),
    paint("Pure White", [0.94, 0.95, 0.93]),
    paint("Silver Stone Metallic", [0.58, 0.60, 0.58]),
    paint("Titanium Gray Metallic", [0.33, 0.36, 0.38]),
    paint("Sunburst Yellow", [0.95, 0.72, 0.08]),
];

const CAMARO_PALETTE: &[PaintColor] = &[
    paint("Victory Red", [0.78, 0.06, 0.06]),
    paint("Rally Yellow", [0.93, 0.75, 0.07]),
    paint("Inferno Orange Metallic", [0.87, 0.25, 0.04]),
    paint("Cyber Gray Metallic", [0.30, 0.32, 0.34]),
    paint("Silver Ice Metallic", [0.67, 0.70, 0.73]),
    paint("Summit White", [0.93, 0.93, 0.91]),
    paint("Black", [0.045, 0.045, 0.05]),
    paint("Aqua Blue Metallic", [0.08, 0.42, 0.62]),
    paint("Imperial Blue Metallic", [0.04, 0.10, 0.32]),
];

const SKORT_PALETTE: &[PaintColor] = &[
    paint("Sunburst Yellow", [0.90, 0.67, 0.08]),
    paint("Brilliant Black", [0.045, 0.045, 0.05]),
    paint("Pearl White", [0.93, 0.93, 0.90]),
    paint("Silver", [0.62, 0.64, 0.65]),
    paint("Graphite Gray", [0.25, 0.26, 0.28]),
    paint("Crimson Red", [0.70, 0.06, 0.07]),
    paint("Cobalt Blue", [0.06, 0.20, 0.62]),
    paint("British Racing Green", [0.04, 0.22, 0.12]),
    paint("Copper Orange", [0.80, 0.30, 0.06]),
    paint("Violet Metallic", [0.30, 0.10, 0.45]),
];

const MERCEDES_PALETTE: &[PaintColor] = &[
    paint("Blue-Black Metallic", [0.05, 0.08, 0.13]),
    paint("Astral Silver Metallic", [0.80, 0.81, 0.82]),
    paint("Smoke Silver Metallic", [0.55, 0.52, 0.47]),
    paint("Almandine Red Metallic", [0.42, 0.08, 0.13]),
    paint("Nautical Blue Metallic", [0.10, 0.20, 0.32]),
    paint("Anthracite Gray Metallic", [0.24, 0.25, 0.26]),
    paint("Diamond Blue", [0.36, 0.49, 0.60]),
    paint("Malachite Green", [0.18, 0.42, 0.26]),
];

const SHELBY_PALETTE: &[PaintColor] = &[
    paint("Lime Gold", [0.67, 0.62, 0.25]),
    paint("Nightmist Blue", [0.12, 0.20, 0.32]),
    paint("Dark Moss Green", [0.18, 0.25, 0.13]),
    paint("Wimbledon White", [0.92, 0.91, 0.86]),
    paint("Candy Apple Red", [0.74, 0.07, 0.09]),
    paint("Acapulco Blue", [0.16, 0.36, 0.62]),
    paint("Raven Black", [0.045, 0.045, 0.05]),
    paint("Bronze Metallic", [0.48, 0.34, 0.18]),
];

const S2000_PALETTE: &[PaintColor] = &[
    paint("Silverstone Metallic", [0.68, 0.70, 0.71]),
    paint("Berlina Black", [0.045, 0.045, 0.05]),
    paint("Grand Prix White", [0.94, 0.95, 0.93]),
    paint("New Formula Red", [0.80, 0.06, 0.06]),
    paint("Rio Yellow Pearl", [0.95, 0.80, 0.12]),
    paint("Apex Blue Pearl", [0.12, 0.20, 0.55]),
    paint("Suzuka Blue Metallic", [0.18, 0.42, 0.62]),
];

const CLIO_PALETTE: &[PaintColor] = &[
    paint("Glacier White", [0.92, 0.93, 0.92]),
    paint("Liquid Yellow", [0.95, 0.78, 0.08]),
    paint("Flamme Red", [0.78, 0.08, 0.06]),
    paint("Profond Black", [0.045, 0.045, 0.05]),
    paint("Platine Grey", [0.55, 0.57, 0.58]),
];

const LOTUS_PALETTE: &[PaintColor] = &[
    paint("Metallic Green", [0.06, 0.24, 0.13]),
    paint("Metallic Yellow", [0.93, 0.74, 0.08]),
    paint("Metallic Black", [0.045, 0.045, 0.05]),
    paint("Metallic Red", [0.72, 0.07, 0.08]),
    paint("Monaco White", [0.92, 0.93, 0.92]),
    paint("Essex Blue", [0.10, 0.25, 0.45]),
    paint("Chrome Orange", [0.90, 0.35, 0.06]),
    paint("Silver Blue", [0.55, 0.65, 0.75]),
];

/// Curated palette for a car catalog id, or the generic fallback palette.
pub(crate) fn palette_for(car_id: &str) -> &'static [PaintColor] {
    match car_id {
        "mazda-rx7" | "mazda-rx7-drift" => RX7_PALETTE,
        "sc-deckard-conejo" => CAMARO_PALETTE,
        "skort" => SKORT_PALETTE,
        "mercedes-190e-evo2" => MERCEDES_PALETTE,
        "shelby-gt500" => SHELBY_PALETTE,
        "honda-s2000-gt" => S2000_PALETTE,
        "renault-clio-cup" => CLIO_PALETTE,
        "lotus-3-eleven" => LOTUS_PALETTE,
        _ => FALLBACK_PALETTE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(palette: &[PaintColor]) -> Vec<&'static str> {
        palette.iter().map(|entry| entry.name).collect()
    }

    fn assert_palette(car_id: &str, expected: &[(&'static str, [f32; 3])]) {
        let palette = palette_for(car_id);
        let expected: Vec<PaintColor> = expected
            .iter()
            .map(|(name, color)| paint(name, *color))
            .collect();
        assert_eq!(palette, expected.as_slice(), "palette for {car_id}");
    }

    #[test]
    fn curated_palettes_resolve_by_car_id_with_exact_entries() {
        assert_palette(
            "mazda-rx7",
            &[
                ("Vintage Red", [0.72, 0.09, 0.10]),
                ("Montego Blue Mica", [0.05, 0.30, 0.26]),
                ("Innocent Blue Mica", [0.07, 0.25, 0.58]),
                ("Brilliant Black", [0.06, 0.055, 0.06]),
                ("Pure White", [0.94, 0.95, 0.93]),
                ("Silver Stone Metallic", [0.58, 0.60, 0.58]),
                ("Titanium Gray Metallic", [0.33, 0.36, 0.38]),
                ("Sunburst Yellow", [0.95, 0.72, 0.08]),
            ],
        );
        assert_eq!(palette_for("mazda-rx7-drift"), palette_for("mazda-rx7"));
        assert_palette(
            "sc-deckard-conejo",
            &[
                ("Victory Red", [0.78, 0.06, 0.06]),
                ("Rally Yellow", [0.93, 0.75, 0.07]),
                ("Inferno Orange Metallic", [0.87, 0.25, 0.04]),
                ("Cyber Gray Metallic", [0.30, 0.32, 0.34]),
                ("Silver Ice Metallic", [0.67, 0.70, 0.73]),
                ("Summit White", [0.93, 0.93, 0.91]),
                ("Black", [0.045, 0.045, 0.05]),
                ("Aqua Blue Metallic", [0.08, 0.42, 0.62]),
                ("Imperial Blue Metallic", [0.04, 0.10, 0.32]),
            ],
        );
        assert_palette(
            "skort",
            &[
                ("Sunburst Yellow", [0.90, 0.67, 0.08]),
                ("Brilliant Black", [0.045, 0.045, 0.05]),
                ("Pearl White", [0.93, 0.93, 0.90]),
                ("Silver", [0.62, 0.64, 0.65]),
                ("Graphite Gray", [0.25, 0.26, 0.28]),
                ("Crimson Red", [0.70, 0.06, 0.07]),
                ("Cobalt Blue", [0.06, 0.20, 0.62]),
                ("British Racing Green", [0.04, 0.22, 0.12]),
                ("Copper Orange", [0.80, 0.30, 0.06]),
                ("Violet Metallic", [0.30, 0.10, 0.45]),
            ],
        );
        assert_palette(
            "mercedes-190e-evo2",
            &[
                ("Blue-Black Metallic", [0.05, 0.08, 0.13]),
                ("Astral Silver Metallic", [0.80, 0.81, 0.82]),
                ("Smoke Silver Metallic", [0.55, 0.52, 0.47]),
                ("Almandine Red Metallic", [0.42, 0.08, 0.13]),
                ("Nautical Blue Metallic", [0.10, 0.20, 0.32]),
                ("Anthracite Gray Metallic", [0.24, 0.25, 0.26]),
                ("Diamond Blue", [0.36, 0.49, 0.60]),
                ("Malachite Green", [0.18, 0.42, 0.26]),
            ],
        );
        assert_palette(
            "shelby-gt500",
            &[
                ("Lime Gold", [0.67, 0.62, 0.25]),
                ("Nightmist Blue", [0.12, 0.20, 0.32]),
                ("Dark Moss Green", [0.18, 0.25, 0.13]),
                ("Wimbledon White", [0.92, 0.91, 0.86]),
                ("Candy Apple Red", [0.74, 0.07, 0.09]),
                ("Acapulco Blue", [0.16, 0.36, 0.62]),
                ("Raven Black", [0.045, 0.045, 0.05]),
                ("Bronze Metallic", [0.48, 0.34, 0.18]),
            ],
        );
        assert_palette(
            "honda-s2000-gt",
            &[
                ("Silverstone Metallic", [0.68, 0.70, 0.71]),
                ("Berlina Black", [0.045, 0.045, 0.05]),
                ("Grand Prix White", [0.94, 0.95, 0.93]),
                ("New Formula Red", [0.80, 0.06, 0.06]),
                ("Rio Yellow Pearl", [0.95, 0.80, 0.12]),
                ("Apex Blue Pearl", [0.12, 0.20, 0.55]),
                ("Suzuka Blue Metallic", [0.18, 0.42, 0.62]),
            ],
        );
        assert_palette(
            "renault-clio-cup",
            &[
                ("Glacier White", [0.92, 0.93, 0.92]),
                ("Liquid Yellow", [0.95, 0.78, 0.08]),
                ("Flamme Red", [0.78, 0.08, 0.06]),
                ("Profond Black", [0.045, 0.045, 0.05]),
                ("Platine Grey", [0.55, 0.57, 0.58]),
            ],
        );
        assert_palette(
            "lotus-3-eleven",
            &[
                ("Metallic Green", [0.06, 0.24, 0.13]),
                ("Metallic Yellow", [0.93, 0.74, 0.08]),
                ("Metallic Black", [0.045, 0.045, 0.05]),
                ("Metallic Red", [0.72, 0.07, 0.08]),
                ("Monaco White", [0.92, 0.93, 0.92]),
                ("Essex Blue", [0.10, 0.25, 0.45]),
                ("Chrome Orange", [0.90, 0.35, 0.06]),
                ("Silver Blue", [0.55, 0.65, 0.75]),
            ],
        );
    }

    #[test]
    fn per_car_option_counts_and_primary_colors_are_curated() {
        let cases = [
            ("mazda-rx7", 8, "Vintage Red"),
            ("mazda-rx7-drift", 8, "Vintage Red"),
            ("sc-deckard-conejo", 9, "Victory Red"),
            ("skort", 10, "Sunburst Yellow"),
            ("mercedes-190e-evo2", 8, "Blue-Black Metallic"),
            ("shelby-gt500", 8, "Lime Gold"),
            ("honda-s2000-gt", 7, "Silverstone Metallic"),
            ("renault-clio-cup", 5, "Glacier White"),
            ("lotus-3-eleven", 8, "Metallic Green"),
        ];
        for (car_id, count, primary) in cases {
            let palette = palette_for(car_id);
            assert_eq!(palette.len(), count, "option count for {car_id}");
            assert_eq!(palette[0].name, primary, "first/primary paint for {car_id}");
        }
        assert_eq!(
            names(palette_for("skort"))[0],
            "Sunburst Yellow",
            "Skort keeps its signature yellow first"
        );
    }

    #[test]
    fn fallback_palette_is_the_original_generic_list() {
        let fallback = palette_for("");
        assert_eq!(fallback, palette_for("gp67-kuiper-t81"));
        assert_eq!(fallback, palette_for("not-a-real-car"));
        assert_eq!(
            names(fallback),
            vec![
                "Red", "Blue", "Yellow", "Green", "Orange", "Black", "White", "Pink", "Navy",
                "Cyan",
            ]
        );
        assert_eq!(fallback[0].color, [0.78, 0.08, 0.06]);
        assert_eq!(fallback[2].name, "Yellow");
        assert_eq!(fallback[9].color, [0.02, 0.56, 0.55]);
    }

    #[test]
    fn palette_index_wraps_modulo_palette_length() {
        let clio = palette_for("renault-clio-cup");
        assert_eq!(clio[7 % clio.len()].name, "Flamme Red");
        assert_eq!(clio[10 % clio.len()].name, "Glacier White");
        let rx7 = palette_for("mazda-rx7");
        assert_eq!(rx7[11 % rx7.len()].name, "Brilliant Black");
        let fallback = palette_for("unknown");
        assert_eq!(fallback[12 % fallback.len()].name, "Yellow");
    }
}
