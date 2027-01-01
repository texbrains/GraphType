use super::{
    budget::{CURVE_EVALUATIONS, CURVE_WORK, FRAME_WORK},
    *,
};
use crate::numeric::Continuity;
fn coordinates() -> CoordinateSystem {
    CoordinateSystem::new((0., 0.), [-6., 6.], [-4., 4.], [1., 1.]).unwrap()
}
#[test]
fn mapping_validates_positive_ranges_and_independent_scales() {
    let c = CoordinateSystem::new((10., 20.), [-2., 4.], [-3., 1.], [2., 4.]).unwrap();
    assert_eq!(c.corners(), [(6., 8.), (18., 24.)]);
    assert!(CoordinateSystem::new((0., 0.), [-1., 1.], [-1., 1.], [0., 1.]).is_none());
    assert!(CoordinateSystem::new((1e300, 0.), [-1., 1.], [-1., 1.], [1., 1.]).is_none());
}
#[test]
fn continuous_curve_and_domain_clip() {
    let mut budget = SampleBudget::new();
    let p = sample(
        coordinates(),
        [-2., 2.],
        (600., 400.),
        &mut budget,
        1,
        |x| Some(x * x),
        |[a, b]| {
            (
                Continuity::Continuous,
                Some([
                    if a <= 0. && b >= 0. {
                        0.
                    } else {
                        (a * a).min(b * b)
                    },
                    (a * a).max(b * b),
                ]),
            )
        },
    );
    assert_eq!(p.strokes.len(), 1);
    assert!(!p.uncertain && !p.undefined && !p.exhausted);
    assert_eq!(p.strokes[0].first(), Some(&(-2., 4.)));
    assert_eq!(p.strokes[0].last(), Some(&(2., 4.)));
    assert!(p.strokes[0].len() > 32 && p.evaluations <= CURVE_EVALUATIONS);
}
#[test]
fn pole_and_piecewise_jump_never_join_across_boundary() {
    let mut budget = SampleBudget::new();
    let pole = 0.123456789;
    let sample_pole = sample(
        coordinates(),
        [-6., 6.],
        (600., 400.),
        &mut budget,
        1,
        |x| Some(1. / (x - pole)),
        |[a, b]| {
            if a <= pole && pole <= b {
                (Continuity::Uncertain, None)
            } else {
                (
                    Continuity::Continuous,
                    Some([
                        (1. / (a - pole)).min(1. / (b - pole)),
                        (1. / (a - pole)).max(1. / (b - pole)),
                    ]),
                )
            }
        },
    );
    assert!(sample_pole.strokes.len() >= 2);
    for path in sample_pole.strokes {
        assert!(path.iter().all(|p| p.0 < pole) || path.iter().all(|p| p.0 > pole));
        assert!(path.iter().all(|p| (-4.0..=4.0).contains(&p.1)));
    }
    let jump = sample(
        coordinates(),
        [-6., 6.],
        (600., 400.),
        &mut budget,
        1,
        |x| Some(if x < pole { -1. } else { 1. }),
        |[a, b]| {
            if a <= pole && pole <= b {
                (Continuity::Uncertain, None)
            } else {
                (
                    Continuity::Continuous,
                    Some(if b < pole { [-1., -1.] } else { [1., 1.] }),
                )
            }
        },
    );
    assert!(jump.uncertain && jump.strokes.len() >= 2);
    assert!(jump
        .strokes
        .iter()
        .all(|p| p.windows(2).all(|w| w[0].1 == w[1].1)));
}
#[test]
fn undefined_domain_and_budget_are_bounded() {
    let mut budget = SampleBudget::new();
    let sqrt = sample(
        coordinates(),
        [-6., 6.],
        (600., 400.),
        &mut budget,
        1,
        |x| Some(x.sqrt()),
        |[a, b]| {
            if b < 0. {
                (Continuity::Undefined, None)
            } else if a >= 0. {
                (Continuity::Continuous, Some([a.sqrt(), b.sqrt()]))
            } else {
                (Continuity::Uncertain, None)
            }
        },
    );
    assert!(sqrt.undefined && !sqrt.strokes.is_empty());
    assert!(sqrt.strokes.iter().flatten().all(|p| p.0 >= 0.));
    let mut budget = SampleBudget {
        remaining: 100,
        work_remaining: FRAME_WORK,
    };
    let hard = sample(
        coordinates(),
        [-6., 6.],
        (600., 400.),
        &mut budget,
        1,
        |x| Some((100000. * x).sin()),
        |_| (Continuity::Continuous, Some([-1., 1.])),
    );
    assert!(hard.exhausted);
    assert_eq!(hard.evaluations, 100);
    assert_eq!(budget.remaining, 0);
}
#[test]
fn aliased_probes_do_not_pass_the_interval_enclosure_and_work_is_bounded() {
    // 150 base cells, each with quarter probes: this oscillation makes
    // every initial probe nearly zero. The conservative enclosure
    // reveals missing extrema and forces refinement rather than a flat line.
    let mut budget = SampleBudget::new();
    let result = sample(
        coordinates(),
        [-6., 6.],
        (600., 400.),
        &mut budget,
        1,
        |x| Some((2. * std::f64::consts::PI * 50. * (x + 6.)).sin()),
        |_| (Continuity::Continuous, Some([-1., 1.])),
    );
    assert!(result.exhausted || result.strokes.iter().flatten().any(|p| p.1.abs() > 0.5));
    let mut budget = SampleBudget::new();
    let expensive = sample(
        coordinates(),
        [-6., 6.],
        (600., 400.),
        &mut budget,
        1024,
        |x| Some((1e9 * x).sin()),
        |_| (Continuity::Continuous, Some([-1., 1.])),
    );
    assert!(expensive.exhausted);
    assert!(expensive.work <= CURVE_WORK && expensive.evaluations <= CURVE_WORK / 1024);
}
