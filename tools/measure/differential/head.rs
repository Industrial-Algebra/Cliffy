#![allow(deprecated, unused_imports)]
use cliffy_alive::{Force, ForceType, PhysicsConfig, PhysicsEngine, UICell, UICellType};
use cliffy_core::{GeometricState as S, Rotor, Versor, GA3};
use cliffy_protocols::{delta::*, observation::RotorObservation as Q, VectorClock};
use cliffy_test::prelude::{GeometricError, ImpossibleInvariant, RareInvariant, TestResult as T};
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    Arc,
};
fn v(x: f64, y: f64, z: f64) -> GA3 {
    S::from_vector(x, y, z).multivector()
}
fn bits(m: &GA3) -> String {
    (0..8)
        .map(|i| format!("{:016x}", m.get(i).to_bits()))
        .collect::<Vec<_>>()
        .join(" ")
}
fn show(tag: &str, m: &GA3) {
    println!(
        "{tag} bits={} values={:?}",
        bits(m),
        (0..8).map(|i| m.get(i)).collect::<Vec<_>>()
    );
}
fn physics(x: f64) {
    let a = UICell::new_at_position(UICellType::ButtonCore, GA3::zero());
    let b = UICell::new_at_position(UICellType::ButtonCore, v(x, 0., 0.));
    let mut engine = PhysicsEngine::new(PhysicsConfig {
        enable_collisions: false,
        ..PhysicsConfig::default()
    });
    engine.add_cell(&a);
    engine.add_cell(&b);
    for (cell, d) in [(&a, 0.), (&b, x)] {
        let p = engine.get_physics_mut(&cell.id()).unwrap();
        p.set_position(v(d, 0., 0.));
        p.mass = 1.;
        p.friction = 0.;
    }
    engine.step(1.);
    let p = engine.get_physics(&a.id()).unwrap();
    show(&format!("spring/{x:e}"), &p.velocity);
    let mut e = PhysicsEngine::new(PhysicsConfig {
        max_velocity: 5e-16,
        enable_collisions: false,
        ..PhysicsConfig::default()
    });
    e.add_cell(&a);
    e.get_physics_mut(&a.id())
        .unwrap()
        .set_velocity(v(x, 0., 0.));
    e.step(0.);
    show(
        &format!("limit/{x:e}"),
        &e.get_physics(&a.id()).unwrap().velocity,
    );
    show(
        &format!("force/{x:e}"),
        &Force::new(ForceType::Gravity, 1., v(x, 0., 0.)).direction,
    );
}
fn extra_physics(x: f64, local: Option<ForceType>, collision: bool) {
    let a = UICell::new_at_position(UICellType::ButtonCore, GA3::zero());
    let b = UICell::new_at_position(UICellType::ButtonCore, v(x, 0., 0.));
    let mut e = PhysicsEngine::new(PhysicsConfig {
        enable_collisions: collision,
        ..PhysicsConfig::default()
    });
    for (cell, d) in [(&a, 0.), (&b, x)] {
        e.add_cell(cell);
        let p = e.get_physics_mut(&cell.id()).unwrap();
        p.set_position(v(d, 0., 0.));
        p.mass = 1.;
        p.friction = 0.;
    }
    if let Some(t) = local {
        e.add_local_force(a.id(), b.id(), Force::new(t, 1., v(1., 0., 0.)));
        if matches!(t, ForceType::Damping) {
            e.get_physics_mut(&a.id())
                .unwrap()
                .set_velocity(v(1., 0., 0.));
        }
    }
    e.step(1.);
    let pa = e.get_physics(&a.id()).unwrap();
    let pb = e.get_physics(&b.id()).unwrap();
    println!(
        "extra/{x:e}/{local:?}/{collision} va={} vb={} gap={:?}",
        pa.velocity.get(1),
        pb.velocity.get(1),
        (pb.position_vector() - pa.position_vector()).get(1)
    );
}
fn main() {
    for theta in [1e-8, 1e-7, 1e-6] {
        let rr = Rotor::xy(theta);
        println!(
            "a6/{theta:e} e12={:?} scalar={:?} angle={:?} typed_e12={:?} slerp1_e12={:?}",
            rr.as_multivector().get(3),
            rr.as_multivector().get(0),
            rr.angle(),
            rr.to_amari_rotor().as_multivector().get(3),
            rr.slerp(1.).as_multivector().get(3)
        );
    }
    let axial = Rotor::from_axis_angle(f64::MAX, f64::MAX, 0., std::f64::consts::PI);
    println!("a7 e3={:?}", axial.transform(&v(0., 0., 1.)).get(4));
    let mut data = cliffy_protocols::observation::ObservationSet::new();
    data.insert(cliffy_protocols::observation::Observation::new_rotor(
        uuid::Uuid::nil(),
        0,
        Q {
            w: 0.,
            x: f64::MAX,
            y: f64::MAX,
            z: 0.,
        },
    ));
    let json = data.to_json_string().unwrap();
    let back = cliffy_protocols::observation::ObservationSet::from_json_str(&json).unwrap();
    println!(
        "wire_consensus {:?}",
        cliffy_protocols::projection::rotor_consensus(&back)
    );
    let sphere = cliffy_test::manifold::unit_sphere();
    let input = v(f64::MAX, f64::MAX, 0.);
    let got = sphere.project(&input);
    println!(
        "sphere/large ({:?},{:?}) contains={}",
        got.get(1),
        got.get(2),
        sphere.contains(&got)
    );
    let sph = cliffy_wasm::unit_sphere();
    let got = sph.project(&[0., f64::MAX, f64::MAX, 0., 0., 0., 0., 0.]);
    println!(
        "wasm_sphere/large ({:?},{:?}) contains={}",
        got[1],
        got[2],
        sph.contains(&got)
    );
    let tiny = f64::from_bits(1);
    for x in [2e-162, 1e-200, 1e200, tiny, f64::MAX] {
        show(
            &format!("e1check/{x:e}"),
            Versor::reflection(x, 0., 0.).as_multivector(),
        );
    }
    let max = f64::MAX;
    let mut cases = vec![
        (1., 2., 3.),
        (3., 4., 0.),
        (0.1, 0.2, 0.3),
        (max, max, 0.),
        (1e-14, 1e-15, 0.),
        (0., 1e-162, 0.),
        (0., 1e-161, 0.),
        (0., 2e-162, 0.),
    ];
    for d in [
        0.,
        tiny,
        f64::MIN_POSITIVE,
        1e-300,
        1e-200,
        1e-160,
        1e-15,
        1e-14,
        1e-13,
        1e-10,
        1.,
        1e150,
        1e200,
        1e300,
    ] {
        cases.push((0., d, 0.));
        if d < 10. {
            physics(d);
        }
    }
    for d in [0., 1e-15, 1e-14, 1e-14_f64.next_up(), 2.] {
        if d > 1e-14 {
            physics(d);
        }
        extra_physics(d, None, true);
        for t in [ForceType::Gravity, ForceType::Alignment, ForceType::Damping] {
            extra_physics(d, Some(t), false);
        }
    }
    for &(x, y, z) in &cases {
        let n = S::from_vector(x, y, z).magnitude();
        println!("norm/{x:e},{y:e},{z:e} {:016x} {n:?}", n.to_bits());
    }
    for (x, y, z) in cases.into_iter().chain([
        (1e-200, 1.6e-200, 0.),
        (1e300, 1.6e300, 0.),
        (tiny, 2. * tiny, 0.),
        (1., -2., 1.),
        (-1., -2., -3.),
        (1., f64::NAN, 2.),
        (f64::INFINITY, 1., 0.),
        (0., max, 0.),
        (0., 1e200, 0.),
        (0., 1e-200, 0.),
        (0., tiny, 0.),
        (max, tiny, 1e-300),
        (tiny, -2. * tiny, tiny),
    ]) {
        let key = format!("{x:e},{y:e},{z:e}");
        let s = S::from_vector(x, y, z);
        let calls = Arc::new(AtomicUsize::new(0));
        let c = calls.clone();
        let _sub = s.subscribe(move |_| {
            c.fetch_add(1, Relaxed);
        });
        let u = s.normalize().map(|n| bits(&n.multivector()));
        let ok = s.normalize_mut();
        println!(
            "unit/{key} norm={u:?} mut={ok} calls={} result={}",
            calls.load(Relaxed),
            bits(&s.multivector())
        );
        let r = Versor::reflection(x, y, z);
        show(&format!("reflect/{key}"), r.as_multivector());
    }
    for a in [
        0.,
        1e-8,
        1e-6,
        0.1,
        1.,
        1.23,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
        5.7,
    ] {
        for (x, y, z) in [(1., 0., 0.), (1., 2., 3.), (0.1, 0.2, 0.3), (1., 2., -0.5)] {
            let t = format!("{a:?}/{x}/{y}/{z}");
            let r = Rotor::from_axis_angle(x, y, z, a);
            show(&format!("rotor/{t}"), r.as_multivector());
            show(&format!("typed/{t}"), r.to_amari_rotor().as_multivector());
            let f = (a * 0.5).sin() / (x * x + y * y + z * z).sqrt();
            let q = Q {
                w: (a * 0.5).cos(),
                x: x * f,
                y: y * f,
                z: z * f,
            };
            let oq = q.to_amari_rotor();
            // HEAD adaptation (round-2 triage): a refused conversion is an
            // all-NaN row, so the checker still sees the case.
            #[cfg(feature = "head")]
            match oq {
                Some(oq) => show(&format!("obs/{t}"), oq.as_multivector()),
                None => show(&format!("obs/{t}"), &GA3::from_coefficients(vec![f64::NAN; 8])),
            }
        }
    }
    for xyz in [(1., 2., 3.), (1., 1., 1.), (12., 16., 19.)] {
        println!(
            "ordinary/{xyz:?} {:016x}",
            S::from_vector(xyz.0, xyz.1, xyz.2).magnitude().to_bits()
        );
    }
    for i in 1..=45 {
        for j in 1..=45 {
            for k in 1..=45 {
                println!(
                    "grid/{i}/{j}/{k} {:016x}",
                    S::from_vector(i as f64, j as f64, k as f64)
                        .magnitude()
                        .to_bits()
                );
            }
        }
    }
    #[cfg(feature = "head")]
    attack();
}
#[cfg(feature = "head")]
include!("attack.rs");
