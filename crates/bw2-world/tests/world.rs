use bw2_script::vm::{Host, Stack, Value};
use bw2_world::{
    progress,
    toolbar::{Artefact, Button, FOR_SALE, OWNED, TRIBUTES},
    AdvisorAct, Aim, ClipInfo, Fixture, Sound, World,
};

fn call(w: &mut World, id: u32, arguments: &[f32]) -> Stack {
    let mut s = Stack::default();
    arguments.iter().for_each(|&a| s.push(Value::float(a)));
    w.call(id, &mut s);
    s
}
const MOVE: u32 = 130;
const FOCUS: u32 = 129;
const EYE: u32 = 128;
const QUEUE: u32 = 23;
const PLAY: u32 = 22;

fn world() -> World {
    World::new([0.0; 3], [0.0, 0.0, 1.0])
}

#[test]
fn camera_glides_and_a_cut_interrupts_it() {
    let mut w = world();
    call(&mut w, MOVE, &[10.0, 0.0, 0.0, 4.0]);
    w.advance(1.0);
    assert_eq!(w.view().eye, [2.5, 0.0, 0.0]);
    assert_eq!(call(&mut w, 159, &[]).pop(), Value::bool(false));
    w.advance(9.0);
    assert_eq!(w.view().eye, [10.0, 0.0, 0.0]);
    assert_eq!(call(&mut w, 159, &[]).pop(), Value::bool(true));
    call(&mut w, MOVE, &[0.0, 0.0, 0.0, 4.0]);
    call(&mut w, EYE, &[5.0, 6.0, 7.0]);
    w.advance(1.0);
    assert_eq!(w.view().eye, [5.0, 6.0, 7.0]);
}

#[test]
fn easing_is_smooth_and_complete() {
    for (ease_in, ease_out) in [(0.0, 0.0), (4.0, 4.0), (2.0, 0.0), (30.0, 10.0)] {
        assert_eq!(progress(0.0, 20.0, ease_in, ease_out), 0.0);
        assert_eq!(progress(20.0, 20.0, ease_in, ease_out), 1.0);
        let samples: Vec<f32> = (0..=2000)
            .map(|i| progress(i as f32 / 100.0, 20.0, ease_in, ease_out))
            .collect();
        assert!(samples
            .windows(2)
            .all(|w| w[1] >= w[0] && w[1] - w[0] < 0.0012));
    }
    assert_eq!(progress(0.0, 0.0, 0.0, 0.0), 1.0);
}

#[test]
fn path_passes_through_every_point() {
    let mut w = world();
    for (x, time) in [(10.0, 0.0), (20.0, 2.0), (50.0, 3.0), (40.0, 1.0)] {
        call(&mut w, QUEUE, &[x, 1.0, 2.0, x, 0.0, 9.0, time]);
    }
    call(&mut w, PLAY, &[0.0, 0.0, 0.0]);
    let mut x = |dt: f32| {
        w.advance(dt);
        assert_eq!(w.view().focus[0], w.view().eye[0]);
        w.view().eye[0]
    };
    for (dt, expected) in [
        (0.0, 10.0),
        (2.0, 20.0),
        (3.0, 50.0),
        (1.0, 40.0),
        (5.0, 40.0),
    ] {
        assert!((x(dt) - expected).abs() < 1e-3);
    }
}

#[test]
fn path_starts_from_the_current_camera_when_the_first_point_takes_time() {
    let mut w = world();
    call(&mut w, QUEUE, &[8.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0]);
    call(&mut w, PLAY, &[0.0, 0.0, 0.0]);
    w.advance(1.0);
    assert!((w.view().eye[0] - 4.0).abs() < 1e-4);
}

#[test]
fn only_one_script_at_a_time_takes_the_camera() {
    let mut w = world();
    assert_eq!(call(&mut w, 154, &[]).pop(), Value::bool(true));
    assert_eq!(call(&mut w, 154, &[]).pop(), Value::bool(false));
    call(&mut w, 155, &[]);
    assert_eq!(call(&mut w, 154, &[]).pop(), Value::bool(true));
}

#[test]
fn things_timers_and_properties() {
    let mut w = world();
    let mut s = Stack::default();
    for v in [
        Value::int(1),
        Value::int(0),
        Value::float(3.0),
        Value::float(4.0),
        Value::float(5.0),
    ] {
        s.push(v);
    }
    w.call(151, &mut s);
    let marker = s.pop();
    s.push(marker);
    w.call(147, &mut s);
    assert_eq!(s.pop_vector(), [3.0, 4.0, 5.0]);
    for v in [Value::int(1), marker, Value::float(0.4)] {
        s.push(v);
    }
    w.call(146, &mut s);
    s.push(Value::int(1));
    s.push(marker);
    w.call(145, &mut s);
    assert_eq!(s.pop().as_f32(), 0.4);
    let timer = call(&mut w, 261, &[3.0]).pop();
    w.advance(1.0);
    s.push(timer);
    w.call(262, &mut s);
    assert_eq!(s.pop().as_f32(), 2.0);
    assert!(s.is_empty());
}

#[test]
fn unknown_functions_keep_the_stack_balanced() {
    let mut w = world();
    call(&mut w, FOCUS, &[1.0, 2.0, 3.0]);
    let s = call(&mut w, 620, &[0.0; 11]);
    assert_eq!((s.len(), w.missing.get(&620)), (1, Some(&1)));
}

#[test]
fn villager_walks_then_plays_an_animation() {
    let mut w = world();
    let mut s = Stack::default();
    for v in [
        Value::int(4),
        Value::int(24),
        Value::float(0.0),
        Value::float(2.0),
        Value::float(0.0),
    ] {
        s.push(v);
    }
    w.call(151, &mut s);
    let man = s.pop();
    let played = |w: &mut World| {
        let mut s = Stack::default();
        s.push(man);
        w.call(187, &mut s);
        s.pop() == Value::bool(true)
    };
    s.push(man);
    for v in [2.8, 2.0, 0.0, 0.0, 0.0, 0.0] {
        s.push(Value::float(v));
    }
    w.call(157, &mut s);
    assert!(s.is_empty());
    w.advance(1.0);
    let t = &w.things()[&man.bits];
    assert!((t.position[0] - 1.4).abs() < 1e-4 && t.facing == [1.0, 0.0]);
    assert!(!played(&mut w));
    w.advance(1.5);
    assert_eq!(w.things()[&man.bits].position, [2.8, 2.0, 0.0]);
    assert!(played(&mut w));

    // Il nome vuoto è l'unico testo senza un programma: basta a provare la durata.
    w.clips.insert(
        String::new(),
        ClipInfo {
            seconds: 2.0,
            distance: 0.0,
        },
    );
    for (loops, after_three_seconds) in [(1.0, true), (2.0, false), (-1.0, true)] {
        s.push(Value::int(0));
        s.push(man);
        for v in [loops, 1.0, 0.2] {
            s.push(Value::float(v));
        }
        w.call(645, &mut s);
        w.advance(3.0);
        assert_eq!(played(&mut w), after_three_seconds);
    }
    assert!(w.things()[&man.bits].animation().is_some());
}

#[test]
fn people_stand_on_the_ground_unless_they_are_high_above_it() {
    let mut w = world();
    w.ground = Some(Box::new(|_, _| 10.0));
    // Persona sepolta, appena sospesa, in alto; un segnaposto resta dove dice lo script.
    for (kind, y, expected) in [
        (4, 2.0, 10.0),
        (4, 11.0, 10.0),
        (4, 30.0, 30.0),
        (1, 2.0, 2.0),
    ] {
        let mut s = Stack::default();
        s.push(Value::int(kind));
        s.push(Value::int(0));
        for v in [0.0, y, 0.0] {
            s.push(Value::float(v));
        }
        w.call(151, &mut s);
        assert_eq!(w.things()[&s.pop().bits].position[1], expected);
    }
}

#[test]
fn camera_follows_a_thing_until_told_otherwise() {
    let mut w = world();
    let mut s = Stack::default();
    let floats = |s: &mut Stack, v: &[f32]| v.iter().for_each(|&f| s.push(Value::float(f)));
    s.push(Value::int(4));
    s.push(Value::int(24));
    floats(&mut s, &[0.0; 3]);
    w.call(151, &mut s);
    let man = s.pop();
    s.push(man);
    floats(&mut s, &[0.0, 5.0, 10.0]);
    w.call(376, &mut s);
    assert_eq!(w.view().eye, [0.0, 5.0, 10.0]);
    // Cammina di 2 unità al secondo, mentre la distanza della telecamera raddoppia.
    s.push(Value::int(12));
    s.push(man);
    floats(&mut s, &[0.2]);
    w.call(146, &mut s);
    s.push(man);
    floats(&mut s, &[20.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    w.call(157, &mut s);
    floats(&mut s, &[0.0, 5.0, 20.0, 1.0]);
    w.call(651, &mut s);
    w.advance(1.0);
    let eye = w.view().eye;
    assert!((eye[0] - 2.0).abs() < 1e-4 && eye[2] == 20.0, "{eye:?}");
    floats(&mut s, &[1.0, 2.0, 3.0]);
    w.call(128, &mut s);
    w.advance(1.0);
    assert_eq!(w.view().eye, [1.0, 2.0, 3.0]);
}

#[test]
fn altitude_is_measured_from_the_ground_and_angle_turns() {
    let mut w = world();
    w.ground = Some(Box::new(|_, _| 10.0));
    let mut s = Stack::default();
    for v in [
        Value::int(8),
        Value::int(38),
        Value::float(0.0),
        Value::float(9.0),
        Value::float(0.0),
    ] {
        s.push(v);
    }
    w.call(151, &mut s);
    let pot = s.pop();
    for (property, value) in [(25, -0.1), (2, 90.0)] {
        s.push(Value::int(property));
        s.push(pot);
        s.push(Value::float(value));
        w.call(146, &mut s);
    }
    let t = &w.things()[&pot.bits];
    assert!((t.position[1] - 9.9).abs() < 1e-4);
    assert!((t.facing[0] - 1.0).abs() < 1e-4 && t.facing[1].abs() < 1e-4);
}

#[test]
fn spoken_lines_wait_for_each_other_and_last_as_long_as_the_voice() {
    let mut w = world();
    w.sounds.lines = vec![1.0, 2.0];
    let mut s = Stack::default();
    for line in 0..2 {
        for v in [0, line, 0, 0, 0] {
            s.push(Value::int(v));
        }
        w.call(140, &mut s);
        assert!(s.is_empty());
    }
    let read = |w: &mut World| {
        let mut s = Stack::default();
        w.call(142, &mut s);
        s.pop() == Value::bool(true)
    };
    assert_eq!(w.sounds.queue, [Sound::Speech { line: 0 }]);
    w.advance(1.1);
    assert_eq!(w.sounds.queue.last(), Some(&Sound::Speech { line: 1 }));
    assert!(!read(&mut w));
    w.advance(2.1);
    assert!(read(&mut w));
}

/// Chiama una funzione per nome.
fn named(w: &mut World, name: &str, arguments: &[Value]) -> Stack {
    let id = (0..2000).find(|&i| bw2_script::native(i).is_some_and(|n| n.name == name));
    let mut s = Stack::default();
    arguments.iter().for_each(|&a| s.push(a));
    w.call(id.unwrap(), &mut s);
    s
}
/// Delle due `CALL_BUILDING_IN_TOWN`, quella che cerca edifici finiti.
fn finished(w: &mut World, arguments: &[Value]) -> Stack {
    let mut s = Stack::default();
    arguments.iter().for_each(|&a| s.push(a));
    w.call(453, &mut s);
    s
}

fn floats(values: &[f32]) -> Vec<Value> {
    values.iter().map(|&v| Value::float(v)).collect()
}
fn person(w: &mut World, at: [f32; 3]) -> Value {
    let mut arguments = vec![Value::int(4), Value::int(0)];
    arguments.extend(floats(&at));
    named(w, "CREATE", &arguments).pop()
}
fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
}

#[test]
fn relative_positions_turn_with_the_thing() {
    let mut w = world();
    let me = person(&mut w, [10.0, 5.0, 10.0]);
    let ahead = |w: &mut World| {
        let mut arguments = vec![me];
        arguments.extend(floats(&[0.0, 1.0, -2.0]));
        named(w, "GET_WORLD_POSITION", &arguments).pop_vector()
    };
    assert!(near(ahead(&mut w), [10.0, 6.0, 8.0]));
    let mut turn = vec![me];
    turn.extend(floats(&[20.0, 5.0, 10.0]));
    named(&mut w, "SET_FOCUS", &turn);
    assert!(near(ahead(&mut w), [12.0, 6.0, 10.0]));
    let focus = named(&mut w, "GET_FOCUS_POSITION", &[me]).pop_vector();
    assert!(near(focus, [11.0, 5.0, 10.0]));

    let mut target = |angle| {
        let from_to = floats(&[0.0, 0.0, 0.0, 9.0, 0.0, 0.0, 2.0, angle]);
        named(&mut w, "GET_TARGET_RELATIVE_POS", &from_to).pop_vector()
    };
    assert!(near(target(0.0), [2.0, 0.0, 0.0]));
    assert!(near(target(180.0), [-2.0, 0.0, 0.0]));
}

#[test]
fn geometry_questions() {
    let mut w = world();
    w.water = 3.0;
    let mut ask = |name: &str, arguments: &[f32]| named(&mut w, name, &floats(arguments)).pop();
    let line = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let same = [&[0.0, 0.0, 5.0, 3.0, 9.0, 1.0][..], &line].concat();
    let split = [&[0.0, 0.0, 5.0, 3.0, 9.0, -1.0][..], &line].concat();
    let name = "IS_POSITIONS_ON_THE_SAME_SIDE_OF_THE_LINE";
    assert_eq!(ask(name, &same), Value::bool(true));
    assert_eq!(ask(name, &split), Value::bool(false));
    let under = "POSSITION_UNDER_WATER";
    assert_eq!(ask(under, &[0.0, 2.0, 0.0]), Value::bool(true));
    assert_eq!(ask(under, &[0.0, 4.0, 0.0]), Value::bool(false));
    let seen = "POS_FIELD_OF_VIEW";
    assert_eq!(ask(seen, &[0.5, 0.0, 8.0]), Value::bool(true));
    assert_eq!(ask(seen, &[0.0, 0.0, -8.0]), Value::bool(false));
}

#[test]
fn slow_motion_slows_people_but_not_the_clock() {
    let mut w = world();
    let me = person(&mut w, [0.0; 3]);
    let mut walk = vec![me];
    walk.extend(floats(&[100.0, 0.0, 0.0, 0.0]));
    walk.extend([Value::int(0), Value::bool(true)]);
    named(&mut w, "MOVE_GAME_THING", &walk);
    let timer = named(&mut w, "CREATE_TIMER", &floats(&[10.0])).pop();
    named(&mut w, "SET_GAMESPEED", &floats(&[0.5]));
    w.advance(2.0);
    assert!((w.things()[&me.bits].position[0] - 1.4).abs() < 1e-3);
    let left = named(&mut w, "GET_TIMER_TIME_REMAINING", &[timer]).pop();
    assert_eq!(left, Value::float(8.0));
    named(&mut w, "END_GAME_SPEED", &[]);
    w.advance(1.0);
    assert!((w.things()[&me.bits].position[0] - 2.8).abs() < 1e-3);
}

#[test]
fn time_of_day_limbo_shake_and_stored_camera() {
    let mut w = world();
    named(&mut w, "SET_GAME_TIME", &floats(&[10.0]));
    named(&mut w, "MOVE_GAME_TIME", &floats(&[12.0, 4.0]));
    w.advance(2.0);
    let hour = named(&mut w, "GET_GAME_TIME", &[]).pop();
    assert_eq!(hour, Value::float(11.0));

    let me = person(&mut w, [1.0, 2.0, 3.0]);
    named(&mut w, "MOVE_OBJECT_TO_LIMBO", &[me]);
    assert!(w.things()[&me.bits].limbo);
    let mut back = vec![me];
    back.extend(floats(&[7.0, 8.0, 9.0]));
    back.push(Value::bool(true));
    named(&mut w, "RELEASE_OBJECT_FROM_LIMBO", &back);
    let thing = &w.things()[&me.bits];
    assert_eq!((thing.limbo, thing.position), (false, [7.0, 8.0, 9.0]));

    let still = w.view();
    named(&mut w, "STORE_CAMERA_DETAILS", &[]);
    named(&mut w, "SHAKE_CAMERA", &floats(&[8.0]));
    w.advance(0.13);
    assert_ne!(w.view().focus, still.focus);
    named(&mut w, "STOP_SHAKE_CAMERA", &[]);
    assert_eq!(w.view().focus, still.focus);
    call(&mut w, EYE, &[5.0, 6.0, 7.0]);
    named(&mut w, "RESTORE_CAMERA_DETAILS", &[]);
    assert_eq!(w.view().eye, still.eye);
}

#[test]
fn effects_follow_their_host_and_end() {
    let mut w = world();
    let me = person(&mut w, [1.0, 0.0, 0.0]);
    let mut on_me = |seconds| {
        let arguments = [
            Value::int(0),
            Value::float(0.5),
            Value::float(2.0),
            me,
            Value::float(seconds),
            Value::ZERO,
        ];
        named(&mut w, "VISUAL_EFFECT_OBJECT_WITH_STRING", &arguments).pop()
    };
    let (short, endless) = (on_me(1.0), on_me(-1.0));
    let mut colour = vec![endless];
    colour.extend(floats(&[255.0, 0.0, 51.0]));
    named(&mut w, "SET_OBJECT_COLOUR", &colour);
    let mut to = vec![me];
    to.extend(floats(&[9.0, 1.0, 0.0]));
    named(&mut w, "SET_POSITION", &to);
    w.advance(0.5);
    let fire = &w.things()[&endless.bits];
    assert_eq!((fire.position, fire.scale()), ([9.0, 1.0, 0.0], 2.0));
    let effect = fire.effect.as_ref().unwrap();
    assert_eq!((effect.strength, effect.tint), (0.5, [1.0, 0.0, 0.2, 1.0]));
    assert!(w.things().contains_key(&short.bits));
    w.advance(0.6);
    assert!(!w.things().contains_key(&short.bits) && w.things().contains_key(&endless.bits));
    named(&mut w, "OBJECT_DELETE", &[me, Value::ZERO, Value::ZERO]);
    w.advance(0.1);
    assert!(w.things().is_empty());
}

#[test]
fn scripts_see_the_hand() {
    let mut w = world();
    let me = person(&mut w, [1.0, 0.0, 0.0]);
    assert_eq!(
        w.things()[&me.bits].pickable(),
        Some(bw2_world::Pick::Person)
    );
    named(&mut w, "SET_ID_PICKUPABLE", &[Value::int(0), me]);
    assert_eq!(w.things()[&me.bits].pickable(), None);

    let clicked = |w: &mut World| {
        let arguments = [me, Value::int(0), Value::int(0)];
        named(w, "GAME_THING_CLICKED", &arguments).pop().bits != 0
    };
    assert!(!clicked(&mut w));
    w.hand.click(me.bits);
    assert!(clicked(&mut w) && clicked(&mut w));
    named(&mut w, "CLEAR_CLICKED_OBJECT", &[Value::int(0)]);
    assert!(!clicked(&mut w));

    w.hand.over = Some(me.bits);
    let over = named(&mut w, "GET_OBJECT_HAND_IS_OVER", &[]).pop();
    assert_eq!(over.bits, me.bits);
    w.carry(me.bits, [5.0, 6.0, 7.0], None);
    w.advance(0.1);
    assert_eq!(w.things()[&me.bits].position, [5.0, 6.0, 7.0]);
}

#[test]
fn objectives_nest_and_complete() {
    let mut w = world();
    let int = Value::int;
    let zero = Value::float(0.0);
    let mut set = |name, a: &[Value]| {
        named(&mut w, name, a);
        let list = w.visible_objectives();
        list.iter()
            .map(|e| (e.depth, e.line, e.done))
            .collect::<Vec<_>>()
    };
    for (id, line) in [(80, 10), (81, 11)] {
        // Senza testo non c'è niente da mostrare.
        set("SET_OBJECTIVE", &[zero, int(id), Value::float(1.0), int(0)]);
        let text = [zero, int(id), int(line), Value::float(-1.0)];
        set("SET_OBJECTIVE_TEXT", &text);
    }
    let list = set("SET_OBJECTIVE_PARENT", &[zero, int(81), int(80)]);
    assert_eq!(list, [(0, 10, false), (1, 11, false)]);
    let done = [zero, int(81), Value::float(1.0)];
    assert_eq!(
        set("SET_OBJETIVE_CURRENT", &done),
        [(0, 10, true), (1, 11, true)]
    );
    assert_eq!(set("DISABLE_OBJECTIVE", &[zero, int(81)]).len(), 1);
    // Lo stesso numero serve per il compito dopo, che non è ancora svolto.
    let again = set("SET_OBJECTIVE", &[zero, int(81), Value::float(1.0), int(0)]);
    assert_eq!(again, [(0, 10, false), (1, 11, false)]);
    set("DISABLE_OBJECTIVE", &[zero, int(81)]);
    assert!(set("ENABLE_DISABLE_OBJECTIVE_MENU", &[int(0)]).is_empty());
    set("ENABLE_DISABLE_OBJECTIVE_MENU", &[int(1)]);
    // Un giro di parentele non blocca nulla.
    set("SET_OBJECTIVE_PARENT", &[zero, int(80), int(81)]);
    assert!(set("RESET_ALL_OBJECTIVES", &[zero]).is_empty());
}

#[test]
fn scripts_know_what_is_held_or_flying() {
    let mut w = world();
    let me = person(&mut w, [1.0, 0.0, 0.0]);
    let read =
        |w: &mut World, property| named(w, "GET_PROPERTY", &[Value::int(property), me]).pop();
    assert_eq!(read(&mut w, 9), Value::bool(false));
    w.hand.held = Some(me.bits);
    w.carry(me.bits, [0.0; 3], None);
    assert_eq!(read(&mut w, 9), Value::bool(true));
    assert_eq!(read(&mut w, 5), Value::bool(false));
    w.hand.held = None;
    w.carry(me.bits, [0.0; 3], Some(20.0));
    assert_eq!(read(&mut w, 5), Value::bool(true));
    assert_eq!(read(&mut w, 12), Value::float(20.0));
    w.free(me.bits);
    assert_eq!(read(&mut w, 5), Value::bool(false));
}

fn fixture(kind: u32, x: f32, built: f32) -> Fixture {
    let model = format!("m_{kind}_{x}");
    Fixture {
        kind,
        position: [x, 0.0, 0.0],
        built,
        town: None,
        building: None,
        door: Some([x, 0.0, 2.0]),
        parts: vec![(model, [x, 0.0, 0.0, 1.0, 1.0, 0.0])],
    }
}

/// `CALL_NEAR` con qualunque sottotipo.
fn call_near(w: &mut World, kind: i32, x: f32, reach: f32) -> Value {
    let mut arguments = vec![Value::int(kind), Value::int(5000)];
    arguments.extend(floats(&[x, 0.0, 0.0, reach, 0.0, 0.0]));
    named(w, "CALL_NEAR", &arguments).pop()
}

#[test]
fn scripts_find_what_stands_on_the_island() {
    let mut w = world();
    w.fixtures = vec![
        fixture(22, 3.0, 1.0),
        fixture(22, 8.0, 1.0),
        fixture(2, 0.0, 1.0),
    ];
    assert_eq!(call_near(&mut w, 22, 100.0, 5.0).bits, 0);
    let tree = call_near(&mut w, 22, 0.0, 10.0);
    assert_eq!(w.things()[&tree.bits].position, [3.0, 0.0, 0.0]);
    // Lo stesso albero resta lo stesso oggetto, e da ora lo disegna il mondo.
    assert_eq!(call_near(&mut w, 22, 0.0, 10.0).bits, tree.bits);
    assert_eq!(w.taken().len(), 1);
    assert!(!w.things()[&tree.bits].is_still());
    // Una casa finita resta disegnata con l'isola finché nessuno la cambia.
    let house = call_near(&mut w, 2, 0.0, 5.0);
    assert!(w.things()[&house.bits].is_still() && w.taken().is_empty());
    let mut s = named(&mut w, "GET_OBJECT_EP", &[Value::float(1.0), house]);
    assert_eq!(s.pop_vector(), [0.0, 0.0, 2.0]);
    // Ciò che la mano ha portato via non si trova più.
    w.forget(&("m_22_8".into(), [8.0, 0.0, 0.0, 1.0, 1.0, 0.0]));
    assert!(w.fixtures.is_empty());
}

#[test]
fn a_building_grows_to_exactly_one() {
    let mut w = world();
    w.fixtures = vec![fixture(2, 0.0, 0.01)];
    let house = call_near(&mut w, 2, 0.0, 5.0);
    let property = |w: &mut World| {
        let mut s = named(w, "GET_PROPERTY", &[Value::int(23), house]);
        s.pop().as_f32()
    };
    assert!(w.things()[&house.bits].rise() < 0.02);
    for _ in 0..40 {
        let built = property(&mut w) + 0.03;
        let arguments = [Value::int(23), house, Value::float(built)];
        named(&mut w, "SET_PROPERTY", &arguments);
    }
    assert_eq!(property(&mut w), 1.0);
    assert_eq!(w.things()[&house.bits].rise(), 1.0);
}

#[test]
fn a_felled_tree_falls_and_is_no_longer_found() {
    let mut w = world();
    w.fixtures = vec![fixture(22, 0.0, 1.0)];
    let tree = call_near(&mut w, 22, 0.0, 5.0);
    let mut arguments = vec![tree];
    arguments.extend(floats(&[5.0, 0.0, 0.0, 0.1, 0.0, 0.0, 0.0]));
    named(&mut w, "SET_HEADING_AND_SPEED", &arguments);
    assert_eq!(w.things()[&tree.bits].lean(), 0.0);
    w.advance(5.0);
    assert!((w.things()[&tree.bits].lean() - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    assert_eq!(call_near(&mut w, 22, 0.0, 5.0).bits, 0);
}

#[test]
fn random_numbers_are_whole_and_reach_both_ends() {
    let mut w = world();
    let drawn: Vec<f32> = (0..200)
        .map(|_| {
            let mut s = named(&mut w, "RANDOM", &floats(&[1.0, 3.0]));
            s.pop().as_f32()
        })
        .collect();
    assert!(drawn.iter().all(|v| [1.0, 2.0, 3.0].contains(v)));
    assert!([1.0, 2.0, 3.0].iter().all(|v| drawn.contains(v)));
}

#[test]
fn stores_remember_what_they_hold() {
    let mut w = world();
    let mut arguments = vec![Value::int(16), Value::int(1)];
    arguments.extend(floats(&[0.0; 3]));
    let store = named(&mut w, "CREATE", &arguments).pop();
    for _ in 0..2 {
        named(
            &mut w,
            "ADD_RESOURCE",
            &[Value::int(1), Value::float(400.0), store],
        );
    }
    let mut held = |kind| {
        let mut s = named(&mut w, "GET_RESOURCE", &[Value::int(kind), store]);
        s.pop().as_f32()
    };
    assert_eq!((held(1), held(0)), (800.0, 0.0));
}

/// Un oggetto creato da uno script.
fn thing(w: &mut World, kind: i32, x: f32) -> Value {
    let mut arguments = vec![Value::int(kind), Value::int(0)];
    arguments.extend(floats(&[x, 0.0, 0.0]));
    named(w, "CREATE", &arguments).pop()
}

#[test]
fn a_repeated_search_can_ask_for_different_things() {
    let mut w = world();
    w.fixtures = (1..=3).map(|x| fixture(33, x as f32, 1.0)).collect();
    let mut next = |fresh| {
        let mut arguments = vec![Value::int(33), Value::int(5000)];
        arguments.extend(floats(&[0.0, 0.0, 0.0, 10.0]));
        arguments.extend([Value::int(0), Value::int(fresh)]);
        named(&mut w, "CALL_NEAR", &arguments).pop().bits
    };
    let found = [next(1), next(1), next(1)];
    assert!(found[0] != found[1] && found[1] != found[2] && found[0] != found[2]);
    assert_eq!((next(1), next(0)), (0, found[0]));
}

#[test]
fn scripts_learn_what_a_thrown_thing_has_hit() {
    let mut w = world();
    let (rock, other) = (thing(&mut w, 33, 0.0), thing(&mut w, 33, 5.0));
    let hits = |w: &mut World| {
        let land = named(w, "GAME_THING_HIT_LAND", &[rock]).pop().bits != 0;
        (land, named(w, "GAME_THING_HIT_THING", &[rock]).pop().bits)
    };
    assert_eq!(hits(&mut w), (false, 0));
    w.touched(rock.bits, false, Some(other.bits));
    w.touched(rock.bits, true, None);
    assert_eq!(hits(&mut w), (true, other.bits));
    // Riprenderlo in mano fa ricominciare da capo.
    w.carry(rock.bits, [0.0; 3], None);
    assert_eq!(hits(&mut w), (false, 0));

    let mut throw = vec![rock];
    throw.extend(floats(&[0.0, 0.0, 8.0, 50.0, 0.0, 0.0, 0.0]));
    named(&mut w, "SET_HEADING_AND_SPEED", &throw);
    assert_eq!(w.launches(), [(rock.bits, [0.0, 0.0, 50.0])]);
    assert!(w.launches().is_empty());
}

#[test]
fn only_what_scripts_do_not_protect_is_damaged() {
    let mut w = world();
    let (man, house) = (person(&mut w, [0.0; 3]), thing(&mut w, 2, 4.0));
    let damaged = |w: &mut World| named(w, "OBJECT_HAS_DAMAGE_CLEAVE", &[house]).pop().bits != 0;
    for (safe, broken) in [(1, false), (0, true)] {
        for id in [man, house] {
            named(&mut w, "SET_INDESTRUCTABLE", &[Value::int(safe), id]);
        }
        w.ram([5.0, 1.0, 0.0]);
        assert_eq!(damaged(&mut w), broken);
        assert_eq!(w.hurt(man.bits, 2.0), broken);
        assert_eq!(w.things()[&man.bits].is_dead(), broken);
    }
}

#[test]
fn objective_texts_can_hold_a_number() {
    let mut w = world();
    let (int, float) = (Value::int, Value::float);
    named(
        &mut w,
        "SET_OBJECTIVE",
        &[float(0.0), int(81), float(1.0), int(0)],
    );
    for (value, shown) in [(5.0, Some(5)), (0.0, Some(0)), (-1.0, None)] {
        let text = [float(0.0), int(81), int(7), float(value)];
        named(&mut w, "SET_OBJECTIVE_TEXT", &text);
        assert_eq!(w.visible_objectives()[0].value, shown);
    }
    named(&mut w, "RESET_OBJECTIVE", &[float(0.0), int(81)]);
    assert!(w.visible_objectives().is_empty());
}

#[test]
fn advisors_enter_point_act_and_leave() {
    let mut w = world();
    let (int, float) = (Value::int, Value::float);
    w.advisors.speakers = vec![1, 2, 0];
    let act = |clip: &str| AdvisorAct {
        clip: clip.into(),
        lines: vec![1, 0],
        seconds: 0.0,
    };
    w.advisors.acts = vec![act("scena_g"), act("scena_e")];
    w.sounds.lines = vec![1.0; 3];
    named(&mut w, "SPIRIT_EJECT", &[int(2)]);
    assert!(w.advisors.both[1].on_stage && !w.advisors.both[0].on_stage);
    let place = [int(1), float(7.0), float(8.0), float(9.0), int(0)];
    named(&mut w, "SPIRIT_POINT_POS", &place);
    let good = &w.advisors.both[0];
    assert!(good.on_stage && good.aim == Some(Aim::Place([7.0, 8.0, 9.0])));

    named(&mut w, "STOP_POINTING", &[int(1)]);
    named(&mut w, "FLY_SPIRIT", &[int(1), float(0.8), float(0.2)]);
    let good = &w.advisors.both[0];
    assert!(good.aim.is_none() && good.spot == Some([0.8, 0.2]));

    // Recitano insieme: le battute si dicono una volta sola, nell'ordine della scena.
    for (who, scene) in [(2, 1), (1, 0)] {
        let scene = [int(who), float(0.25), float(0.75), int(scene), float(1.0)];
        named(&mut w, "PLAY_SPIRIT_ANIM", &scene);
    }
    assert_eq!(w.advisors.both[1].act, Some((1, w.now(), [0.25, 0.75])));
    for line in [Some(1), Some(0), None] {
        assert_eq!(w.sounds.line(), line);
        w.advance(1.01);
    }
    for (who, line, speaks) in [(1, 0, true), (2, 0, false), (2, 1, true), (1, 9, false)] {
        let answer = named(&mut w, "SPIRIT_SPEAKS", &[int(who), int(line)]).pop();
        assert_eq!(answer, Value::bool(speaks));
    }
    // Numeri fuori posto non fanno danni.
    named(&mut w, "SPIRIT_EJECT", &[int(0)]);
    let nothing = [int(9), float(0.5), float(0.5), int(99), float(1.0)];
    named(&mut w, "PLAY_SPIRIT_ANIM", &nothing);
    named(&mut w, "SPIRIT_HOME", &[int(1)]);
    assert!(!w.advisors.both[0].on_stage && w.advisors.both[0].aim.is_none());
    named(&mut w, "END_DIALOGUE", &[]);
    assert!(!w.advisors.both[1].on_stage);
}

const CREATE: u32 = 151;
const PLAY_NUMBERED: u32 = 537;
const DONE: u32 = 714;
const CHANGE: u32 = 813;

fn integers(w: &mut World, id: u32, whole: &[i32], rest: &[f32]) -> Stack {
    let mut s = Stack::default();
    whole.iter().for_each(|&a| s.push(Value::int(a)));
    rest.iter().for_each(|&a| s.push(Value::float(a)));
    w.call(id, &mut s);
    s
}

/// Una mucca che cammina di un metro del modello al secondo e saluta per due secondi.
fn with_cow() -> (World, i32) {
    let mut w = world();
    w.moves = vec!["n_cs_wave".into(), "n_cs_absent".into()];
    for (name, seconds, distance) in [("n_move_walk", 1.0, 26.05), ("n_cs_wave", 2.0, 0.0)] {
        let clip = ClipInfo { seconds, distance };
        w.clips.insert(format!("bcow/{name}"), clip);
    }
    let id = integers(&mut w, CREATE, &[45, 1], &[0.0, 0.0, 0.0]).pop();
    (w, id.bits as i32)
}

#[test]
fn creatures_act_by_number_and_scripts_wait_for_them() {
    let (mut w, cow) = with_cow();
    let done = |w: &mut World| integers(w, DONE, &[cow], &[]).pop() == Value::bool(true);
    integers(&mut w, PLAY_NUMBERED, &[0, cow], &[1.0, -1.0]);
    assert_eq!(
        w.things()[&(cow as u32)].animation(),
        Some(("bcow/n_cs_wave", 0.0))
    );
    assert!(!done(&mut w));
    w.advance(2.1);
    assert!(done(&mut w));
    // Un'animazione che questa specie non ha non deve bloccare la scena.
    for number in [1, 99] {
        integers(&mut w, PLAY_NUMBERED, &[number, cow], &[1.0, -1.0]);
        assert!(done(&mut w));
    }
}

#[test]
fn creatures_grow_and_walk_faster_when_bigger() {
    let (mut w, cow) = with_cow();
    let look = |w: &World| {
        let t = &w.things()[&(cow as u32)];
        (t.scale() * 52.1, t.speed())
    };
    let (height, speed) = look(&w);
    assert!((height - 4.05).abs() < 1e-3 && (speed - 4.05 / 2.0).abs() < 1e-3);
    integers(&mut w, CHANGE, &[cow, 3], &[1.0, 4.0]);
    w.advance(2.0);
    assert!((look(&w).0 - 7.8).abs() < 1e-3);
    w.advance(2.0);
    let (height, speed) = look(&w);
    assert!((height - 11.55).abs() < 1e-3 && (speed - 11.55 / 2.0).abs() < 1e-3);
    integers(&mut w, CHANGE, &[cow, 0], &[-1.0, 0.0]);
    let beast = w.things()[&(cow as u32)].creature.as_ref();
    assert_eq!(beast.map(|c| c.virtue()), Some(-1.0));
}

#[test]
fn creatures_turn_slowly_unless_told_to_snap() {
    let (mut w, cow) = with_cow();
    let facing = |w: &World| w.things()[&(cow as u32)].facing;
    let start = facing(&w);
    integers(&mut w, 158, &[cow], &[10.0, 0.0, 0.0]);
    assert_eq!(facing(&w), start);
    w.advance(0.2);
    assert!(facing(&w)[0] > 0.1 && facing(&w)[0] < 0.9);
    w.advance(1.0);
    assert_eq!(facing(&w), [1.0, 0.0]);
    integers(&mut w, 892, &[cow], &[-10.0, 0.0, 0.0]);
    assert_eq!(facing(&w), [-1.0, 0.0]);
}

#[test]
fn the_chosen_creature_comes_back() {
    let (mut w, cow) = with_cow();
    let mut s = Stack::default();
    s.push(Value::float(0.0));
    s.push(Value::int(cow));
    w.call(205, &mut s);
    assert_eq!(call(&mut w, 308, &[0.0]).pop().bits, cow as u32);
    assert_eq!(call(&mut w, 308, &[1.0]).pop().bits, 0);
    // Il sottotipo 9 è la specie di chi gioca.
    let other = integers(&mut w, CREATE, &[12, 9], &[0.0; 3]).pop().bits;
    assert_eq!(w.things()[&other].sub_kind, 1);
}

#[test]
fn a_shared_camera_leaves_the_hand_free() {
    let mut w = world();
    assert_eq!(call(&mut w, 847, &[]).pop(), Value::bool(true));
    assert!(w.camera_taken && w.camera_shared);
    assert_eq!(call(&mut w, 154, &[]).pop(), Value::bool(false));
    call(&mut w, 848, &[]);
    assert!(!w.camera_taken && !w.camera_shared);
    call(&mut w, 154, &[]);
    assert!(w.camera_taken && !w.camera_shared);
}

#[test]
fn distance_ignores_height() {
    let mut w = world();
    let d = call(&mut w, 149, &[0.0, 50.0, 0.0, 3.0, -7.0, 4.0]).pop();
    assert_eq!(d, Value::float(5.0));
}

#[test]
fn lessons_watch_what_the_player_does_with_the_camera() {
    let mut w = world();
    let doing = |w: &mut World| integers(w, 1060, &[12], &[]).pop() == Value::bool(true);
    assert!(!doing(&mut w));
    w.hand.action = Some(bw2_world::TURN);
    assert!(doing(&mut w));

    integers(&mut w, 186, &[3], &[]);
    let free = w.steering.freedom();
    assert!(free.turn && !free.tilt && !free.zoom && !free.sideways);
    integers(&mut w, 186, &[0], &[]);
    assert!(w.steering.freedom().zoom);

    let total = |w: &mut World, n| integers(w, 876, &[n], &[]).pop();
    // Un tremito non conta, e i due versi si contano a parte.
    w.steered(bw2_world::Motion::Turn(-0.01));
    assert_eq!(total(&mut w, 277), Value::float(0.0));
    w.steered(bw2_world::Motion::Turn(-0.2));
    assert_eq!(total(&mut w, 277), Value::float(2.0));
    assert_eq!(total(&mut w, 278), Value::float(0.0));
    w.steered(bw2_world::Motion::Zoom(-3.0));
    assert_eq!(total(&mut w, 274), Value::float(3.0));
    w.ground = Some(Box::new(|_, _| 4.0));
    w.look([0.0, 10.0, 0.0], [0.0; 3]);
    assert_eq!(call(&mut w, 875, &[]).pop(), Value::float(6.0));
}

#[test]
fn a_demonstration_moves_hand_and_camera_then_ends() {
    let mut w = world();
    let take = |time, x| bw2_world::Take {
        time,
        hand: [x, 0.0, 0.0],
        eye: [x, 9.0, 0.0],
        focus: [x, 0.0, 9.0],
    };
    // Il nome vuoto è quello che si legge senza i testi del programma.
    w.demos
        .insert(String::new(), vec![take(0.0, 0.0), take(1.0, 8.0)]);
    let done = |w: &mut World| call(w, 366, &[]).pop() == Value::bool(true);
    integers(&mut w, 365, &[0, 0, 0], &[]);
    w.advance(0.5);
    assert!(!done(&mut w));
    assert_eq!(w.demonstration(), Some([4.0, 0.0, 0.0]));
    assert_eq!(w.view().eye, [4.0, 9.0, 0.0]);
    assert_eq!(w.hand.action, Some(bw2_world::MOVE));
    w.advance(1.0);
    assert!(done(&mut w) && w.demonstration().is_none() && w.hand.action.is_none());
    // Senza la registrazione la lezione prosegue.
    w.demos.clear();
    integers(&mut w, 365, &[0, 0, 0], &[]);
    w.advance(0.1);
    assert!(done(&mut w));
}

#[test]
fn scripts_choose_how_high_a_sound_is() {
    let mut w = world();
    let mut pitch = |value| {
        integers(&mut w, 836, &[0], &[-1.0, -2.0, value]);
        match w.sounds.queue.pop() {
            Some(bw2_world::Sound::Effect { pitch, .. }) => pitch,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!((pitch(1.4), pitch(-1.0)), (1.4, 1.0));
}

/// La creatura di chi gioca, alta 6,3 metri, con le animazioni che servono ai suoi compiti.
fn with_pet() -> (World, Value) {
    let mut w = world();
    for (name, seconds, distance) in [
        ("n_move_walk", 1.0, 26.05),
        ("n_pickup_front_right", 2.0, 0.0),
        ("n_object_remove_eat", 4.0, 0.0),
        ("n_object_remove_put_down", 2.0, 0.0),
        ("n_punish_head_slap_r", 1.0, 0.0),
        ("n_reward_head", 1.0, 0.0),
    ] {
        let clip = ClipInfo { seconds, distance };
        w.clips.insert(format!("bcow/{name}"), clip);
    }
    let pet = w.adopt_pet(1, [0.0; 3], 0.3);
    (w, pet)
}

fn is(w: &mut World, name: &str, arguments: &[Value]) -> bool {
    named(w, name, arguments).pop() == Value::bool(true)
}

fn seconds(w: &mut World, seconds: f32) {
    (0..(seconds * 20.0) as u32).for_each(|_| w.advance(0.05));
}

/// Preme e lascia subito.
fn tap(w: &mut World, over: Option<u32>) -> bool {
    let taken = w.press(over);
    w.let_go(true);
    taken
}

/// `GET_OBJECT_HELD` di una creatura: quella della mano ha lo stesso nome.
const HELD_BY: u32 = 372;

fn villager(w: &mut World, x: f32) -> Value {
    integers(w, CREATE, &[4, 26], &[x, 0.0, 0.0]).pop()
}

#[test]
fn the_leash_is_taken_with_a_click_and_commands_the_creature() {
    let (mut w, pet) = with_pet();
    let zero = Value::int(0);
    named(&mut w, "SET_LEASH_WORKS", &[zero, pet]);
    tap(&mut w, Some(pet.bits));
    w.toggle_leash();
    assert!(!is(&mut w, "IS_LEASHED", &[pet]));
    named(&mut w, "SET_LEASH_WORKS", &[Value::int(1), pet]);
    assert!(tap(&mut w, Some(pet.bits)));
    assert!(is(&mut w, "IS_LEASHED", &[pet]));
    assert!(w.leash().is_some());
    // Un clic a terra è un ordine, un trascinamento no.
    seconds(&mut w, 1.0);
    w.hand.position = [20.0, 0.0, 0.0];
    assert!(!w.press(None));
    w.let_go(false);
    seconds(&mut w, 1.0);
    assert_eq!(w.things()[&pet.bits].position, [0.0; 3]);
    tap(&mut w, None);
    assert!(is(
        &mut w,
        "MOUSE_BUTTON_DOUBLE_CLICKED_OR_CLICKED",
        &[zero, zero]
    ));
    named(&mut w, "CLEAR_CLICKED_BUTTON", &[zero, zero]);
    assert!(!is(
        &mut w,
        "MOUSE_BUTTON_DOUBLE_CLICKED_OR_CLICKED",
        &[zero, zero]
    ));
    seconds(&mut w, 30.0);
    assert!((w.things()[&pet.bits].position[0] - 20.0).abs() < 0.5);
    w.toggle_leash();
    assert!(!is(&mut w, "IS_LEASHED", &[pet]) && w.leash().is_none());
}

#[test]
fn a_double_click_ties_the_creature_to_a_rock() {
    let (mut w, pet) = with_pet();
    w.fixtures = vec![fixture(33, 12.0, 1.0), fixture(2, 50.0, 1.0)];
    let rock = call_near(&mut w, 33, 12.0, 5.0);
    let house = call_near(&mut w, 2, 50.0, 5.0);
    let twice = [rock, Value::int(1), Value::int(0)];
    assert_eq!(w.still_at([51.0, 0.0, 0.0]), Some(house.bits));
    assert_eq!(w.still_at([30.0, 0.0, 0.0]), None);
    w.toggle_leash();
    tap(&mut w, Some(rock.bits));
    assert!(!is(&mut w, "GAME_THING_CLICKED", &twice));
    // Due clic lontani nel tempo restano due clic.
    seconds(&mut w, 1.0);
    tap(&mut w, Some(rock.bits));
    assert!(!is(&mut w, "IS_LEASHED_TO_OBJECT", &[pet, rock]));
    seconds(&mut w, 0.2);
    tap(&mut w, Some(rock.bits));
    assert!(is(&mut w, "GAME_THING_CLICKED", &twice));
    assert!(is(&mut w, "IS_LEASHED_TO_OBJECT", &[pet, rock]));
    named(&mut w, "ATTACH_OBJECT_LEASH_TO_HAND", &[pet]);
    assert!(!is(&mut w, "IS_LEASHED_TO_OBJECT", &[pet, rock]));
    assert!(is(&mut w, "IS_LEASHED", &[pet]));
}

#[test]
fn a_leashed_creature_can_be_sent_to_what_no_script_has_found() {
    let (mut w, pet) = with_pet();
    w.fixtures = vec![fixture(22, 12.0, 1.0), fixture(35, 40.0, 1.0)];
    assert_eq!(w.point_out([12.0, 0.0, 0.0]), None);
    w.toggle_leash();
    assert_eq!(w.point_out([20.0, 0.0, 0.0]), None);
    let tree = w.point_out([12.5, 0.0, 0.0]).unwrap();
    tap(&mut w, Some(tree));
    tap(&mut w, Some(tree));
    let tied = named(&mut w, "GET_OBJECT_OBJECT_LEASHED_TO", &[pet]).pop();
    assert_eq!(tied.bits, tree);
    // Un campo si trova anche senza guinzaglio in mano: se ne coglie il grano.
    let field = w.point_out([44.0, 0.0, 0.0]).unwrap();
    named(&mut w, "ATTACH_OBJECT_LEASH_TO_HAND", &[pet]);
    tap(&mut w, Some(field));
    let doing = named(&mut w, "GET_CREATURE_CURRENT_ACTION", &[pet]).pop();
    assert_eq!(doing, Value::int(48));
    seconds(&mut w, 40.0);
    assert_eq!(w.things()[&field].rise(), 0.75);
}

#[test]
fn a_creature_picks_up_a_villager_and_eats_or_frees_them() {
    let zero = Value::int(0);
    for (action, eaten) in [(9, true), (49, false)] {
        let (mut w, pet) = with_pet();
        w.ground = Some(Box::new(|_, _| 0.0));
        let who = villager(&mut w, 20.0);
        let order = |w: &mut World, action, target| {
            named(
                w,
                "CREATURE_DO_ACTION",
                &[pet, Value::int(action), target, zero],
            );
        };
        let held = |w: &mut World| integers(w, HELD_BY, &[pet.bits as i32], &[]).pop().bits;
        let done = |w: &mut World| is(w, "HAS_CREATURE_FINISHED_SCRIPT_ACTION", &[pet]);
        order(&mut w, 264, who);
        assert!(!done(&mut w) && held(&mut w) == 0);
        assert_eq!(
            named(&mut w, "GET_CREATURE_CURRENT_ACTION", &[pet]).pop(),
            Value::int(264)
        );
        seconds(&mut w, 40.0);
        assert!(done(&mut w));
        assert_eq!(held(&mut w), who.bits);
        assert!(is(&mut w, "IN_CREATURE_HAND", &[who, pet]));
        assert!(!is(&mut w, "IN_CREATURE_HAND", &[pet, pet]));
        // In mano alla creatura non cammina e chi gioca non può prenderlo.
        assert_eq!(w.things()[&who.bits].pickable(), None);
        assert!(w.things()[&who.bits].position[1] > 1.0);
        order(&mut w, action, who);
        seconds(&mut w, 6.0);
        assert!(done(&mut w) && held(&mut w) == 0);
        assert_eq!(!w.things().contains_key(&who.bits), eaten);
        if !eaten {
            assert_eq!(w.things()[&who.bits].position[1], 0.0);
        }
    }
}

#[test]
fn unknown_creature_actions_are_reported_and_do_not_block() {
    let (mut w, pet) = with_pet();
    let zero = Value::int(0);
    named(
        &mut w,
        "CREATURE_DO_ACTION",
        &[pet, Value::int(82), pet, zero],
    );
    assert!(is(&mut w, "HAS_CREATURE_FINISHED_SCRIPT_ACTION", &[pet]));
    assert_eq!(w.missing.len(), 1);
}

#[test]
fn slow_strokes_reward_and_fast_ones_punish() {
    let feedback = |speed: f32| {
        let (mut w, pet) = with_pet();
        w.toggle_leash();
        assert!(w.press(Some(pet.bits)) && w.petting());
        (0..60).for_each(|_| w.rub(speed, 1.0 / 60.0));
        w.let_go(false);
        assert!(!w.petting());
        let read = |w: &mut World| named(w, "GET_CREATURE_FEEDBACK", &[pet]).pop().as_f32();
        let value = read(&mut w);
        named(
            &mut w,
            "SET_SCRIPT_CREATURE_INTERACT",
            &[Value::int(1), pet],
        );
        assert_eq!(read(&mut w), 0.0);
        (
            value,
            w.things()[&pet.bits].animation().map(|a| a.0.to_owned()),
        )
    };
    let (punished, clip) = feedback(3.0);
    assert!(punished < 0.0);
    assert_eq!(clip.as_deref(), Some("bcow/n_punish_head_slap_r"));
    let (rewarded, clip) = feedback(0.3);
    assert!(rewarded > 0.0);
    assert_eq!(clip.as_deref(), Some("bcow/n_reward_head"));
    assert_eq!(feedback(0.0).0, 0.0);
}

#[test]
fn towns_have_fields_and_buildings() {
    let mut w = world();
    let own = |mut f: Fixture, town, building| {
        (f.town, f.building) = (Some(town), building);
        f
    };
    w.fixtures = vec![
        own(fixture(9, 0.0, 1.0), 3, None),
        own(fixture(35, 5.0, 1.0), 3, None),
        own(fixture(35, 9.0, 1.0), 4, None),
        own(fixture(2, 7.0, 0.5), 3, Some(13)),
    ];
    let town = named(&mut w, "GET_TOWN_WITH_ID", &[Value::float(3.0)]).pop();
    assert_eq!(w.things()[&town.bits].kind, 9);
    assert_eq!(
        named(&mut w, "GET_TOWN_WITH_ID", &[Value::float(8.0)])
            .pop()
            .bits,
        0
    );
    let field = [Value::int(35), Value::int(5000), town, Value::int(1)];
    let first = named(&mut w, "CALL_IN", &field).pop();
    assert_eq!(w.things()[&first.bits].position[0], 5.0);
    // L'unico campo della città è già stato trovato.
    assert_eq!(named(&mut w, "CALL_IN", &field).pop().bits, 0);
    let mut pen = |built| {
        let ask = [Value::int(13), town, Value::float(built), Value::int(0)];
        finished(&mut w, &ask).pop().bits
    };
    assert_eq!(pen(1.0), 0);
    assert_ne!(pen(0.5), 0);
}

#[test]
fn the_creature_travels_to_the_next_island() {
    let (mut w, pet) = with_pet();
    named(
        &mut w,
        "SET_PROPERTY",
        &[Value::int(8), pet, Value::float(0.45)],
    );
    let height = named(&mut w, "GET_PROPERTY", &[Value::int(8), pet]).pop();
    tap(&mut w, Some(pet.bits));
    named(&mut w, "SAVE_MY_CREATURE", &[]);
    let mut next = world();
    next.unpack(w.pack());
    assert!(next.pet().is_none());
    named(
        &mut next,
        "LOAD_MY_CREATURE",
        &[30.0, 0.0, 40.0].map(Value::float),
    );
    let id = next.pet().expect("la creatura è arrivata");
    let arrived = Value { bits: id, ..pet };
    assert_eq!(next.things()[&id].position, [30.0, 0.0, 40.0]);
    assert_eq!(next.things()[&id].sub_kind, 1);
    let loaded = named(&mut next, "GET_PROPERTY", &[Value::int(8), arrived]).pop();
    assert_eq!(loaded, height);
    assert!(
        next.leash().is_none(),
        "il guinzaglio resta sull'altra isola"
    );
    // Senza una creatura messa da parte ci pensa lo script.
    let mut empty = world();
    named(
        &mut empty,
        "LOAD_MY_CREATURE",
        &[30.0, 0.0, 40.0].map(Value::float),
    );
    assert!(empty.pet().is_none());
}

#[test]
fn a_double_click_on_the_ground_asks_to_come_closer() {
    let mut w = world();
    w.hand.position = [20.0, 0.0, 5.0];
    let click = |w: &mut World, still| {
        w.press(None);
        w.let_go(still)
    };
    assert_eq!(click(&mut w, true), None);
    assert_eq!(click(&mut w, true), Some([20.0, 0.0, 5.0]));
    seconds(&mut w, 2.0);
    assert_eq!(click(&mut w, true), None, "troppo tardi");
    assert_eq!(click(&mut w, false), None, "la mano si è spostata");
}

#[test]
fn whoever_is_picked_up_forgets_where_they_were_going() {
    let mut w = world();
    let man = villager(&mut w, 0.0);
    named(
        &mut w,
        "SET_PROPERTY",
        &[Value::int(12), man, Value::float(1.0)],
    );
    let walk = |w: &mut World| {
        let mut s = Stack::default();
        s.push(man);
        for v in [40.0, 0.0, 0.0, 0.0] {
            s.push(Value::float(v));
        }
        s.push(Value::int(0));
        s.push(Value::int(1));
        w.call(157, &mut s);
    };
    walk(&mut w);
    seconds(&mut w, 1.0);
    assert_eq!(named(&mut w, "PLAYED", &[man]).pop(), Value::bool(false));
    w.carry(man.bits, [5.0, 3.0, 5.0], None);
    w.free(man.bits);
    seconds(&mut w, 1.0);
    assert!(is(&mut w, "PLAYED", &[man]));
    assert_eq!(w.things()[&man.bits].position, [5.0, 3.0, 5.0]);
}

#[test]
fn scripts_lay_objects_down_and_see_them_topple() {
    let mut w = world();
    let barrel = integers(&mut w, CREATE, &[8, 35], &[0.0; 3]).pop();
    let id = barrel.bits;
    assert_eq!(w.things()[&id].tilt(), [0.0; 2]);
    let set = [Value::int(3), barrel, Value::float(90.0)];
    named(&mut w, "SET_PROPERTY", &set);
    let [pitch, roll] = w.things()[&id].tilt();
    assert!((pitch.to_degrees() - 90.0).abs() < 1e-3 && roll == 0.0);
    w.tip(id, 30.0);
    let seen = named(&mut w, "GET_PROPERTY", &[Value::int(3), barrel]).pop();
    assert_eq!(seen.as_f32(), 30.0);
    // Chi non sa ancora com'è fatto il modello rimette il lancio in coda.
    w.launch(id, [1.0, 0.0, 0.0]);
    let launched = w.launches();
    assert_eq!(launched, [(id, [1.0, 0.0, 0.0])]);
    assert!(w.launches().is_empty());
}

/// Una città con il suo Magazzino a 50, un campo a 20 e un albero a 80.
fn village() -> (World, Value, Value) {
    let mut w = world();
    let own = |mut f: Fixture, building| {
        (f.town, f.building) = (Some(3), building);
        f
    };
    w.fixtures = vec![
        own(fixture(9, 0.0, 1.0), None),
        own(fixture(2, 50.0, 1.0), Some(7)),
        own(fixture(35, 20.0, 1.0), None),
        fixture(22, 80.0, 1.0),
    ];
    let town = named(&mut w, "GET_TOWN_WITH_ID", &[Value::float(3.0)]).pop();
    let ask = [Value::int(7), town, Value::float(1.0), Value::int(0)];
    let pit = finished(&mut w, &ask).pop();
    (w, town, pit)
}

/// La mano porta qualcosa in un punto e lo lascia.
fn drop_at(w: &mut World, id: Value, x: f32) {
    w.hand.held = Some(id.bits);
    w.hand.position = [x, 0.0, 0.0];
    w.carry(id.bits, [x, 0.0, 0.0], None);
    w.let_go(false);
    w.free(id.bits);
}

fn stored(w: &mut World, kind: i32, at: Value) -> f32 {
    named(w, "GET_RESOURCE", &[Value::int(kind), at])
        .pop()
        .as_f32()
}

fn farmers(w: &mut World, town: Value) -> f32 {
    named(w, "GET_DISCIPLE_COUNT_IN_TOWN", &[Value::int(1), town])
        .pop()
        .as_f32()
}

#[test]
fn people_join_a_town_and_are_counted_until_they_die() {
    let (mut w, town, _) = village();
    let size = |w: &mut World| named(w, "ID_SIZE", &[town]).pop().as_f32();
    assert_eq!(size(&mut w), 0.0);
    let people = [villager(&mut w, 1.0), villager(&mut w, 2.0)];
    for p in people {
        named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
    }
    assert_eq!(size(&mut w), 2.0);
    let ask = [Value::int(4), Value::int(5000), town, Value::int(1)];
    let found = [0, 1].map(|_| named(&mut w, "CALL_IN", &ask).pop().bits);
    assert_ne!(found[0], found[1]);
    assert_eq!(named(&mut w, "CALL_IN", &ask).pop().bits, 0);
    w.hurt(people[0].bits, 1e6);
    assert_eq!(size(&mut w), 1.0);
}

#[test]
fn grain_and_trees_fill_the_storehouse() {
    let (mut w, town, pit) = village();
    w.hand.position = [20.0, 0.0, 0.0];
    let field = w.point_out([20.0, 0.0, 0.0]).unwrap();
    assert_eq!(w.reap(pit.bits), None);
    w.hand.position = [27.0, 0.0, 0.0];
    assert_eq!(w.reap(field), None, "fuori dalle spighe");
    w.hand.position = [20.0, 0.0, 0.0];
    let grain = Value {
        bits: w.reap(field).unwrap(),
        ..town
    };
    w.hand.held = Some(grain.bits);
    let handful = stored(&mut w, 0, grain);
    w.advance(1.0);
    assert!(stored(&mut w, 0, grain) > handful);
    let handful = stored(&mut w, 0, grain);
    drop_at(&mut w, grain, 52.0);
    assert!(!w.things().contains_key(&grain.bits));
    assert_eq!(stored(&mut w, 0, pit), handful);
    // La città attinge al suo Magazzino.
    assert_eq!(stored(&mut w, 0, town), handful);

    let tree = |w: &mut World| Value {
        bits: w.uprooted(&("m_tree".into(), [30.0, 0.0, 0.0, 1.0, 0.0, 0.0])),
        ..town
    };
    let far = tree(&mut w);
    drop_at(&mut w, far, 30.0);
    assert_eq!(stored(&mut w, 1, pit), 0.0);
    drop_at(&mut w, far, 50.0);
    assert!(stored(&mut w, 1, pit) > 0.0);
}

#[test]
fn a_person_left_in_a_field_farms_it() {
    let (mut w, town, pit) = village();
    let p = villager(&mut w, 1.0);
    named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
    let mut near = floats(&[0.0, 0.0, 0.0, 100.0]);
    near.extend([Value::int(0), Value::int(1), Value::int(0)]);
    assert_eq!(named(&mut w, "CALL_ADULT_NEAR", &near).pop().bits, p.bits);
    // In mano sopra il campo sa già che cosa diventerebbe.
    let trade = |w: &mut World| named(w, "GET_DISCIPLE_TYPE", &[p]).pop().bits;
    w.hand.held = Some(p.bits);
    w.hand.position = [20.0, 0.0, 0.0];
    assert_eq!(trade(&mut w), 1);
    assert_eq!(farmers(&mut w, town), 0.0);
    drop_at(&mut w, p, 20.0);
    assert_eq!(farmers(&mut w, town), 1.0);
    assert_eq!(named(&mut w, "CALL_ADULT_NEAR", &near).pop().bits, 0);
    // Finché lo comanda uno script non lavora.
    seconds(&mut w, 60.0);
    assert_eq!(stored(&mut w, 0, pit), 0.0);
    named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
    seconds(&mut w, 120.0);
    assert!(stored(&mut w, 0, pit) > 0.0);
    drop_at(&mut w, p, 80.0);
    assert_eq!((trade(&mut w), farmers(&mut w, town)), (2, 0.0));
    drop_at(&mut w, p, 5.0);
    assert_eq!(trade(&mut w), 0);
}

#[test]
fn only_people_thrown_hard_are_flying() {
    let mut w = world();
    let p = villager(&mut w, 1.0);
    let mut flying = |speed| {
        w.carry(p.bits, [1.0, 1.0, 0.0], Some(speed));
        is(&mut w, "GET_PROPERTY", &[Value::int(5), p])
    };
    assert!(!flying(3.0));
    assert!(flying(20.0));
}

/// La città di `village`, di chi gioca, con la casa C da prendere e del legno nel Magazzino.
fn capital(wood: f32) -> (World, Value, Value) {
    let (mut w, town, pit) = village();
    w.player_town = Some(3);
    named(
        &mut w,
        "SET_BUILD_MENU_OVERRIDE",
        &[1, 2, 1].map(Value::int),
    );
    let add = [Value::int(1), Value::float(wood), pit];
    named(&mut w, "ADD_RESOURCE", &add);
    assert_eq!(stored(&mut w, 1, pit), wood);
    (w, town, pit)
}

fn point(w: &mut World, x: f32, z: f32) {
    w.hand.position = [x, 0.0, z];
    w.advance(0.02);
}

/// Stacca una pianta dal Centro città e la porta in un punto.
fn plan(w: &mut World, x: f32, z: f32) -> u32 {
    point(w, 0.0, 0.0);
    assert!(w.start_building());
    point(w, x, z);
    w.let_go(false);
    point(w, x, z);
    w.hand.held.unwrap()
}

fn houses(w: &mut World, town: Value, built: f32) -> f32 {
    let ask = [
        Value::int(2),
        Value::int(2),
        town,
        Value::float(built),
        Value::int(1),
        Value::int(0),
    ];
    named(w, "GET_NUMBER_TYPES_IN_OBJECT", &ask).pop().as_f32()
}

#[test]
fn a_house_is_pulled_off_the_town_centre_and_placed_with_a_second_click() {
    let (mut w, town, _) = capital(0.0);
    assert!(w.blueprint().is_some());
    // Un clic senza trascinare non stacca niente.
    point(&mut w, 0.0, 0.0);
    assert!(w.start_building());
    w.let_go(true);
    point(&mut w, 0.0, 30.0);
    assert_eq!(w.hand.held, None);

    let house = plan(&mut w, 3.0, 3.0);
    let placeable = |w: &mut World| is(w, "GET_OBJECT_IN_HAND_PLACEABLE", &[]);
    assert!(!placeable(&mut w), "sopra il Centro città");
    assert!(w.start_building());
    assert_eq!(w.hand.held, Some(house), "resta in mano");
    point(&mut w, 0.0, 500.0);
    assert!(!placeable(&mut w), "fuori dall'influenza");
    point(&mut w, 0.0, 30.0);
    assert!(placeable(&mut w));
    assert_eq!(houses(&mut w, town, 0.0), 0.0);
    assert!(w.start_building());
    assert_eq!(w.hand.held, None);
    assert_eq!(houses(&mut w, town, 0.0), 1.0);
    assert_eq!(houses(&mut w, town, 1.0), 0.0);
    // L'altra funzione con lo stesso nome trova i cantieri.
    let ask = [Value::int(2), town, Value::float(0.99), Value::int(0)];
    let site = named(&mut w, "CALL_BUILDING_IN_TOWN", &ask).pop();
    assert_eq!(site.bits, house);
}

#[test]
fn shaking_the_hand_throws_the_plan_away() {
    let (mut w, ..) = capital(0.0);
    let house = plan(&mut w, 0.0, 30.0);
    for i in 0..10 {
        w.advance(0.1);
        point(&mut w, if i % 2 == 0 { 4.0 } else { -4.0 }, 30.0);
    }
    assert_eq!(w.hand.held, None);
    assert!(!w.things().contains_key(&house));
}

#[test]
fn townspeople_build_when_there_is_wood_and_the_job_is_allowed() {
    let (mut w, town, pit) = capital(400.0);
    let p = villager(&mut w, 1.0);
    named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
    named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
    let job = |w: &mut World, free| {
        let ask = [Value::int(free), town, Value::int(12)];
        named(w, "SET_TOWN_JOB_AVAILABILITY", &ask);
    };
    job(&mut w, 0);
    plan(&mut w, 0.0, 30.0);
    w.start_building();
    seconds(&mut w, 300.0);
    assert_eq!(stored(&mut w, 1, pit), 400.0);
    job(&mut w, 1);
    seconds(&mut w, 1200.0);
    assert_eq!(houses(&mut w, town, 1.0), 1.0);
    // Una casa C costa 320.
    assert!((stored(&mut w, 1, pit) - 80.0).abs() < 1.0);
    assert_eq!(named(&mut w, "GET_DISCIPLE_TYPE", &[p]).pop().bits, 0);
}

#[test]
fn a_tree_on_a_site_becomes_its_wood_pile_and_the_hand_builds_with_it() {
    let (mut w, town, _) = capital(0.0);
    let house = plan(&mut w, 0.0, 30.0);
    w.start_building();
    let tree = w.uprooted(&("m_tree".into(), [30.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    w.hand.held = Some(tree);
    w.hand.position = [1.0, 0.0, 30.0];
    w.let_go(false);
    let site = Value {
        bits: house,
        ..town
    };
    let ask = [Value::int(1), site];
    let pile = named(&mut w, "CALL_BUILDING_RESOURCE_IN_TOWN", &ask).pop();
    assert!(stored(&mut w, 1, pile) > 320.0);
    // Tenendo premuto la casa cresce, lasciando si ferma.
    assert!(w.start_building());
    seconds(&mut w, 2.0);
    w.let_go(false);
    let built = |w: &mut World| {
        named(w, "GET_PROPERTY", &[Value::int(23), site])
            .pop()
            .as_f32()
    };
    let half = built(&mut w);
    assert!(half > 0.1 && half < 0.9);
    seconds(&mut w, 2.0);
    assert_eq!(built(&mut w), half);
    assert!(w.start_building());
    seconds(&mut w, 10.0);
    assert_eq!(built(&mut w), 1.0);
    assert!(!w.things().contains_key(&pile.bits));
}

#[test]
fn a_couple_has_children() {
    let (mut w, town, _) = capital(0.0);
    let mut join = |sub, x| {
        let mut new = vec![Value::int(4), Value::int(sub)];
        new.extend(floats(&[x, 0.0, 0.0]));
        let p = named(&mut w, "CREATE", &new).pop();
        named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
        named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
        p
    };
    let (woman, man) = (join(21, 1.0), join(24, 40.0));
    let male = |w: &mut World, p| is(w, "SEX_IS_MALE", &[p]);
    assert!(male(&mut w, man) && !male(&mut w, woman));
    drop_at(&mut w, woman, 39.0);
    let trade = named(&mut w, "GET_DISCIPLE_TYPE", &[woman]).pop();
    assert_eq!(trade.bits, 5);
    let size = |w: &mut World| named(w, "ID_SIZE", &[town]).pop().as_f32();
    assert_eq!(size(&mut w), 2.0);
    seconds(&mut w, 60.0);
    assert!(size(&mut w) > 2.0);
    // Senza case il posto finisce.
    let adults = |w: &World| w.things().values().filter(|t| t.kind == 4).count();
    seconds(&mut w, 60.0);
    assert_eq!(adults(&w), 2, "i figli sono ancora bambini");
    seconds(&mut w, 3000.0);
    assert_eq!(size(&mut w), 40.0);
    assert_eq!(adults(&w), 40, "i figli sono cresciuti");
}

/// La città di `capital` con il Tempio in vendita e i suoi costi.
fn temple(tribute: f32) -> (World, Value, Value) {
    let (mut w, town, pit) = capital(500.0);
    w.costs.insert(10, [300.0, 150.0, 5.0]);
    let known = |i| Artefact {
        price: 40000.0,
        state: if i == 10 { FOR_SALE } else { 3 },
        group: 1,
    };
    w.toolbar.artefacts = (0..20).map(known).collect();
    named(&mut w, "INCREMENT_REWARD", &[Value::float(tribute)]);
    named(&mut w, "ENABLE_DISABLE_TOOLBAR", &[Value::int(1)]);
    (w, town, pit)
}

#[test]
fn the_toolbar_opens_and_tells_scripts_what_it_shows() {
    let (mut w, ..) = temple(0.0);
    let read = |w: &mut World, name| named(w, name, &[]).pop().as_f32();
    assert_eq!(read(&mut w, "GET_TOOLBAR_STATE"), 0.0);
    assert_eq!(read(&mut w, "GET_LAST_TOOLBAR_BUTTON"), -1.0);
    named(&mut w, "SET_TOOLBAR_LOCKED", &[Value::int(0)]);
    w.push(Button::Opener);
    w.shortcut(TRIBUTES);
    assert_eq!(read(&mut w, "GET_TOOLBAR_STATE"), 0.0, "bloccata");
    named(&mut w, "SET_TOOLBAR_LOCKED", &[Value::int(1)]);
    w.push(Button::Opener);
    assert_eq!(read(&mut w, "GET_TOOLBAR_STATE"), 2.0);
    w.push(Button::Tab(TRIBUTES));
    assert_eq!(read(&mut w, "GET_CURRENT_TOOLBAR_MENU"), 4.0);
    assert_eq!(read(&mut w, "GET_LAST_TOOLBAR_BUTTON"), 3.0);
    seconds(&mut w, 2.0);
    assert!(read(&mut w, "GET_TIME_SINCE_LAST_TOOLBAR_BUTTON") > 1.5);
    named(&mut w, "HIGHLIGHT_MENU_ITEM", &[Value::int(22)]);
    assert!(w.toolbar.highlighted(Button::Buy));
    named(&mut w, "CLEAR_HIGHLIGHTED_MENU_ITEM", &[]);
    assert!(!w.toolbar.highlighted(Button::Buy));
    // Lo stesso tasto la richiude; nelle scene filmate non si vede.
    w.shortcut(TRIBUTES);
    assert_eq!(read(&mut w, "GET_TOOLBAR_STATE"), 0.0);
    named(&mut w, "SET_WIDESCREEN", &[Value::int(1)]);
    assert!(!w.toolbar_visible());
}

#[test]
fn tributes_buy_only_what_is_for_sale_and_affordable() {
    let (mut w, ..) = temple(30000.0);
    let state = |w: &mut World| {
        let ask = [Value::int(10)];
        named(w, "GET_RESEARCH_AVAILABILITY", &ask).pop().as_f32()
    };
    w.push(Button::Opener);
    w.push(Button::Tab(TRIBUTES));
    named(&mut w, "CENTER_TRIBUTE_MENU_ON", &[Value::int(10)]);
    w.push(Button::Buy);
    assert_eq!(state(&mut w), 1.0, "costa troppo");
    named(&mut w, "INCREMENT_REWARD", &[Value::float(20000.0)]);
    w.push(Button::Back);
    w.push(Button::Buy);
    assert_eq!(
        (w.toolbar.centre, w.tribute),
        (9, 50000.0),
        "non in vendita"
    );
    w.push(Button::Forward);
    w.push(Button::Buy);
    assert_eq!((state(&mut w), w.tribute), (OWNED as f32, 10000.0));
    w.push(Button::Buy);
    assert_eq!(w.tribute, 10000.0, "si paga una volta sola");
    assert_eq!(w.toolbar.plans(), [10]);
}

#[test]
fn a_temple_needs_wood_and_ore_rocks() {
    let (mut w, town, pit) = temple(0.0);
    let set = [Value::int(10), Value::int(2), Value::float(0.0)];
    named(&mut w, "SET_RESEARCH_AVAILABILITY", &set);
    let p = villager(&mut w, 1.0);
    named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
    named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
    point(&mut w, 0.0, 40.0);
    w.push(Button::Opener);
    w.push(Button::Item(10));
    assert!(w.hand.planning());
    point(&mut w, 0.0, 40.0);
    assert!(w.start_building() && !w.hand.planning());
    let built = |w: &mut World| {
        let ask = [2, 10].map(Value::int);
        let ask = [&ask[..], &[town, Value::float(1.0)], &[Value::int(1); 2]].concat();
        named(w, "GET_NUMBER_TYPES_IN_OBJECT", &ask).pop().as_f32()
    };
    seconds(&mut w, 1500.0);
    assert_eq!(built(&mut w), 0.0, "manca il minerale");
    let ore = [Value::int(2), Value::float(200.0), pit];
    named(&mut w, "ADD_RESOURCE", &ore);
    seconds(&mut w, 4000.0);
    assert_eq!(built(&mut w), 1.0);
    let left = [1, 2].map(|r| stored(&mut w, r, pit));
    assert!((left[0] - 200.0).abs() < 1.0 && (left[1] - 50.0).abs() < 1.0);
}

/// Una città lontana, la numero 7, con tre abitanti.
fn neighbour(w: &mut World) -> Value {
    w.fixtures.push(Fixture {
        kind: 9,
        building: None,
        position: [0.0, 0.0, 300.0],
        town: Some(7),
        ..w.fixtures[0].clone()
    });
    for x in [-2.0, 0.0, 2.0] {
        w.settle(29, false, [x, 300.0], Some(7));
    }
    named(w, "GET_TOWN_WITH_ID", &[Value::float(7.0)]).pop()
}

fn neighbours() -> (World, Value, Value) {
    let (mut w, mine, _) = capital(0.0);
    let other = neighbour(&mut w);
    (w, mine, other)
}

fn status(w: &mut World, town: Value) -> u32 {
    named(w, "GET_TOWN_STATUS", &[town]).pop().bits
}

fn citizens(w: &mut World, town: Value) -> f32 {
    named(w, "ID_SIZE", &[town]).pop().as_f32()
}

#[test]
fn migrants_wait_at_the_border_until_their_flag_is_brought_in() {
    let (mut w, mine, other) = neighbours();
    let before = citizens(&mut w, mine);
    assert_eq!((status(&mut w, other), citizens(&mut w, other)), (0, 3.0));
    named(&mut w, "START_MIGRATION", &[other, mine]);
    let flag = named(&mut w, "MIGRATION_IN_PROGRESS", &[other, mine]).pop();
    assert!(is(&mut w, "THING_VALID", &[flag]));
    seconds(&mut w, 10.0);
    assert_eq!(status(&mut w, other), 0, "in viaggio");
    seconds(&mut w, 300.0);
    assert_eq!(status(&mut w, other), 2);
    let at = w.things()[&flag.bits].position;
    assert!(at[2] > 20.0 && at[2] < 290.0, "ferma a {at:?}");
    // Fuori dall'influenza la gente la segue soltanto.
    let drop = |w: &mut World, z: f32| {
        w.hand.held = Some(flag.bits);
        w.hand.position = [0.0, 0.0, z];
        w.carry(flag.bits, [0.0, 0.0, z], None);
        w.let_go(false);
        w.free(flag.bits);
    };
    drop(&mut w, 200.0);
    seconds(&mut w, 200.0);
    assert_eq!(citizens(&mut w, mine), before);
    drop(&mut w, 5.0);
    assert_eq!(status(&mut w, other), 3);
    seconds(&mut w, 40.0);
    assert_eq!(status(&mut w, other), 1, "ormai trasferiti");
    assert!(!is(&mut w, "THING_VALID", &[flag]));
    assert_eq!(citizens(&mut w, other), 0.0);
    assert_eq!(citizens(&mut w, mine), before + 3.0);
}

#[test]
fn a_grand_town_attracts_people_only_when_allowed() {
    let (mut w, mine, other) = neighbours();
    w.costs.insert(12, [1000.0, 0.0, 3.0]);
    let impresses = named(&mut w, "GET_TOWN_IMPRESSIVENESS", &[mine]).pop();
    assert!(impresses.as_f32() >= 600.0);
    let near = [other, mine, Value::float(-10.0)];
    named(&mut w, "SET_THRESHOLD", &near);
    let leaves = |w: &mut World| {
        seconds(w, 11.0);
        named(w, "MIGRATION_IN_PROGRESS", &[other, mine]).pop().bits != 0
    };
    assert!(!leaves(&mut w), "non può");
    named(
        &mut w,
        "SET_TOWN_CAN_MIGRATE_TO_ANY",
        &[Value::int(1), other],
    );
    let scripts = |w: &mut World, only: i32| {
        let set = [Value::int(only), Value::float(0.0)];
        named(w, "SET_PLAYER_SCRIPT_CONTROL_MIGRATION", &set);
    };
    scripts(&mut w, 1);
    assert!(!leaves(&mut w), "decidono gli script");
    scripts(&mut w, 0);
    assert!(leaves(&mut w));
    let flag = named(&mut w, "MIGRATION_IN_PROGRESS", &[other, mine]).pop();
    named(&mut w, "DECLINE_MIGRATION", &[Value::int(0), flag]);
    assert!(is(&mut w, "THING_VALID", &[flag]));
    named(&mut w, "DECLINE_MIGRATION", &[Value::int(1), flag]);
    assert!(!is(&mut w, "THING_VALID", &[flag]));
}

fn owner(w: &mut World, thing: Value) -> f32 {
    let ask = [Value::int(22), thing];
    named(w, "GET_PROPERTY", &ask).pop().as_f32()
}

/// Un clic a mano ferma.
fn click(w: &mut World, over: Option<u32>, x: f32, z: f32) {
    point(w, x, z);
    w.press(over);
    w.let_go(true);
}

fn banner_near(w: &mut World, x: f32, z: f32) -> Value {
    let mut ask = [58, 5000].map(Value::int).to_vec();
    ask.extend([x, 0.0, z, 30.0].map(Value::float));
    ask.extend([0, 0].map(Value::int));
    named(w, "CALL_NEAR", &ask).pop()
}

#[test]
fn a_platoon_is_recruited_marches_and_takes_a_town() {
    let (mut w, mine, pit) = capital(0.0);
    let other = neighbour(&mut w);
    assert_eq!((owner(&mut w, mine), owner(&mut w, other)), (0.0, 7.0));
    // Un'Armeria finita, con la sua bandiera sul tetto.
    let armoury = integers(&mut w, CREATE, &[2, 15], &[40.0, 0.0, 0.0]).pop();
    w.found(armoury.bits, 15, 3);
    seconds(&mut w, 0.2);
    let roof = banner_near(&mut w, 40.0, 0.0);
    assert!(is(&mut w, "THING_VALID", &[roof]));
    for i in 0..24 {
        w.settle(22 + i % 2, false, [20.0 + i as f32, 12.0], Some(3));
    }
    let held = |w: &mut World| is(w, "ARMY_FLAG_HELD", &[Value::int(0)]);
    let platoon = |w: &mut World| {
        let ask = [Value::int(0), mine, Value::int(0)];
        named(w, "GET_PLATOON_OF_TYPE_IN_TOWN", &ask).pop()
    };
    // Senza minerale non si arma nessuno.
    click(&mut w, Some(roof.bits), 40.0, 0.0);
    assert!(held(&mut w));
    click(&mut w, None, 60.0, 20.0);
    assert!(!held(&mut w) && platoon(&mut w).bits == 0);
    let ore = [Value::int(2), Value::float(600.0), pit];
    named(&mut w, "ADD_RESOURCE", &ore);
    click(&mut w, Some(roof.bits), 40.0, 0.0);
    click(&mut w, None, 60.0, 20.0);
    let men = platoon(&mut w);
    assert!(is(&mut w, "IS_OBJECT_RECRUITING", &[mine]));
    assert_eq!(stored(&mut w, 2, pit), 100.0);
    seconds(&mut w, 120.0);
    assert!(!is(&mut w, "IS_OBJECT_RECRUITING", &[men]));
    assert!(!is(&mut w, "OBJECT_IS_MOVING", &[men]));
    let count = |w: &mut World, name| named(w, name, &[men]).pop().as_f32();
    assert_eq!(count(&mut w, "GET_NUMBER_OF_VILLAGERS_IN_PLATOON"), 20.0);
    assert_eq!(count(&mut w, "GET_SIZE_OF_PLATOON_ACTION_QUEUE"), 0.0);
    let here = w.things()[&men.bits].position;
    assert!((here[0] - 60.0).hypot(here[2] - 20.0) < 3.0, "{here:?}");
    // Una città protetta dagli script non cade; tolta la protezione sì.
    let shield = |w: &mut World, can: i32| {
        named(w, "SET_TOWN_CAN_BE_TAKEN_FORCE", &[Value::int(can), other]);
    };
    shield(&mut w, 0);
    let flag = banner_near(&mut w, here[0], here[2]);
    click(&mut w, Some(flag.bits), here[0], here[2]);
    click(&mut w, None, 1.0, 299.0);
    let attack = [men, Value::int(21), other];
    assert!(is(&mut w, "PLATOON_CURRENT_ACTION_IS_OBJECT", &attack));
    seconds(&mut w, 250.0);
    assert_eq!(owner(&mut w, other), 7.0);
    shield(&mut w, 1);
    seconds(&mut w, 5.0);
    let siege = [other, Value::float(0.0)];
    assert!(is(&mut w, "TOWN_IS_UNDER_TAKEOVER", &siege));
    seconds(&mut w, 40.0);
    assert_eq!(owner(&mut w, other), 0.0);
    assert!(!is(&mut w, "TOWN_IS_UNDER_TAKEOVER", &siege));
    assert_eq!(citizens(&mut w, other), 3.0);
    assert_eq!(count(&mut w, "GET_SIZE_OF_PLATOON_ACTION_QUEUE"), 0.0);
    // Chi è stato conquistato resta dov'è.
    named(&mut w, "START_MIGRATION", &[other, mine]);
    let leaving = named(&mut w, "MIGRATION_IN_PROGRESS", &[other, mine]).pop();
    assert_eq!(leaving.bits, 0);
    // Una bandiera posata su un'Armeria congeda il plotone.
    let here = w.things()[&men.bits].position;
    let flag = banner_near(&mut w, here[0], here[2]);
    click(&mut w, Some(flag.bits), here[0], here[2]);
    click(&mut w, None, 40.0, 0.0);
    assert!(!is(&mut w, "THING_VALID", &[men]));
    assert_eq!(platoon(&mut w).bits, 0);
}

#[test]
fn scripts_learn_that_the_player_moved_the_sun() {
    let mut w = world();
    let read = |w: &mut World, name, args: &[Value]| named(w, name, args).pop().as_f32();
    let changes = [Value::int(341)];
    named(&mut w, "SET_GAME_TIME", &[Value::float(20.0)]);
    named(&mut w, "GAME_TIME_ON_OFF", &[Value::bool(false)]);
    assert!(!is(&mut w, "HAND_OVER_SKY", &[]));
    w.sky.aim(Some(0.0));
    assert!(is(&mut w, "HAND_OVER_SKY", &[]) && w.sky.hold());
    w.sky.aim(Some(0.25));
    assert_eq!(w.sundial().as_deref(), Some("23:00"));
    assert_eq!(read(&mut w, "GET_TOTAL_STATISTIC", &changes), 0.0);
    w.let_go(false);
    assert_eq!(read(&mut w, "GET_TOTAL_STATISTIC", &changes), 1.0);
    assert!(is(&mut w, "SKY_IS_IN_TRANSITION", &[]));
    seconds(&mut w, 5.0);
    assert!(!is(&mut w, "SKY_IS_IN_TRANSITION", &[]));
    assert!((read(&mut w, "GET_GAME_TIME", &[]) - 23.0).abs() < 0.01);
}

/// Un plotone creato da uno script: la riga della tabella, il posto e quanti uomini.
fn troop(w: &mut World, kind: i32, x: f32, size: f32) -> Value {
    let mut all = vec![Value::int(kind)];
    all.extend([x, 0.0, 200.0, size, 0.0].map(Value::float));
    named(w, "CREATE_PLATOON", &all).pop()
}

fn size(w: &mut World, platoon: Value) -> f32 {
    let ask = "GET_NUMBER_OF_VILLAGERS_IN_PLATOON";
    named(w, ask, &[platoon]).pop().as_f32()
}

#[test]
fn enemy_platoons_fight_until_one_is_gone() {
    let (mut w, mine, _) = neighbours();
    let ours = troop(&mut w, 60, 0.0, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    // I predoni non appartengono a nessuno e sono nemici di tutti.
    let raiders = troop(&mut w, 101, 60.0, 6.0);
    assert_eq!((owner(&mut w, ours), owner(&mut w, raiders)), (0.0, 1.0));
    let count = |w: &mut World, side: f32| {
        let ask = "GET_NUM_OF_PLATOON_WARRIROS_OF_PLAYER";
        named(w, ask, &[Value::float(side)]).pop().as_f32()
    };
    assert_eq!((count(&mut w, 0.0), count(&mut w, 1.0)), (20.0, 6.0));
    // Da lontano non si vedono.
    seconds(&mut w, 10.0);
    assert!(!is(&mut w, "GAME_PLATOON_FIGHTING", &[raiders]));
    // Un clic sui nemici manda all'attacco.
    let here = w.things()[&ours.bits].position;
    let flag = banner_near(&mut w, here[0], here[2]);
    click(&mut w, Some(flag.bits), here[0], here[2]);
    click(&mut w, None, 60.0, 200.0);
    let attack = [ours, Value::int(14), raiders];
    assert!(is(&mut w, "PLATOON_CURRENT_ACTION_IS_OBJECT", &attack));
    seconds(&mut w, 30.0);
    assert!(is(&mut w, "PLATOON_MELEE_FIGHTING", &[ours]));
    assert!(is(&mut w, "GAME_PLATOON_FIGHTING", &[raiders]));
    seconds(&mut w, 200.0);
    assert!(!is(&mut w, "THING_VALID", &[raiders]));
    let left = size(&mut w, ours);
    assert!((10.0..=20.0).contains(&left), "{left}");
    assert!(!is(&mut w, "GAME_PLATOON_FIGHTING", &[ours]));
    assert!(is(&mut w, "IS_PLATOON_IDLE", &[ours]));
    // Sei nemici uccisi bastano per salire di livello.
    let level = named(&mut w, "GET_PLATOON_EXPERIENCE", &[ours]).pop();
    assert!(level.as_f32() >= 1.0);
    // I corpi spariscono.
    assert!(!w.things().values().any(|t| t.is_dead()));
}

#[test]
fn platoons_patrol_defend_and_obey_their_town() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let guard = troop(&mut w, 80, 0.0, 10.0);
    named(&mut w, "FLOCK_ATTACH", &[guard, other, Value::int(0)]);
    assert_eq!(owner(&mut w, guard), 1.0);
    let mut route = [59, 5000].map(Value::int).to_vec();
    route.extend([0.0; 3].map(Value::float));
    let route = named(&mut w, "CREATE", &route).pop();
    for x in [10.0, 20.0, 30.0] {
        let at = [x, 0.0, 200.0].map(Value::float);
        named(&mut w, "ADD_WAYPOINT", &[at[0], at[1], at[2], route]);
    }
    for way in [1, 2] {
        named(
            &mut w,
            "MOVE_ALONG_WAYPOINTS",
            &[guard, route, Value::int(way)],
        );
    }
    let orders = |w: &mut World| {
        let ask = "GET_SIZE_OF_PLATOON_ACTION_QUEUE";
        named(w, ask, &[guard]).pop().as_f32()
    };
    assert_eq!(orders(&mut w), 6.0);
    seconds(&mut w, 60.0);
    assert_eq!(orders(&mut w), 0.0);
    for _ in 0..50 {
        let along = [guard, route, Value::int(1)];
        named(&mut w, "MOVE_ALONG_WAYPOINTS", &along);
    }
    assert_eq!(orders(&mut w), 100.0, "la coda ha un limite");
    named(&mut w, "CLEAR_PLATOON_ACTIONS", &[guard]);
    // Chi difende la città accorre quando un plotone nemico si avvicina al Centro.
    let respond = "SET_PLATOON_RESPONSE_TO_TOWN_ATTACK";
    named(&mut w, respond, &[Value::int(1), guard, other]);
    let ours = troop(&mut w, 60, 0.0, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    let silent = "SET_PLATOON_RESPONSE_TO_LOCAL_PLATOON_ATTACK";
    named(&mut w, silent, &[Value::int(0), ours]);
    let take = [Value::int(21), other, ours];
    named(&mut w, "ADD_OBJECT_TO_PLATOON_QUEUE", &take);
    seconds(&mut w, 400.0);
    assert!(!is(&mut w, "THING_VALID", &[guard]));
    assert_eq!((owner(&mut w, other), status(&mut w, other)), (0.0, 5));
}

#[test]
fn enemy_towns_recruit_and_conquer() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let can = [other, Value::int(0), Value::float(30.0)];
    assert!(!is(&mut w, "CAN_TOWN_RECRUIT_PLATOON_OF_SIZE", &can));
    let free = named(&mut w, "ID_ADULT_SIZE", &[other]).pop().as_f32();
    let want = [Value::int(0), other, Value::float(free)];
    let platoon = named(&mut w, "TOWN_RECRUIT_PLATOON_OF_SIZE", &want).pop();
    assert_eq!((size(&mut w, platoon), owner(&mut w, platoon)), (free, 1.0));
    seconds(&mut w, 60.0);
    assert!(!is(&mut w, "IS_OBJECT_RECRUITING", &[platoon]));
    // Se la città cade, i suoi soldati depongono le armi.
    let ours = troop(&mut w, 69, 0.0, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    let take = [Value::int(21), other, ours];
    named(&mut w, "ADD_OBJECT_TO_PLATOON_QUEUE", &take);
    let ask = |w: &mut World, name, of| named(w, name, &[of]).pop().as_f32();
    let armies = "GET_NUM_OF_PLATOONS_OF_PLAYER";
    assert_eq!(ask(&mut w, armies, Value::float(1.0)), 1.0);
    assert_eq!(ask(&mut w, "GET_PLAYER_CAPTURING", other), 7.0);
    seconds(&mut w, 400.0);
    assert_eq!(owner(&mut w, other), 0.0);
    assert!(!is(&mut w, "THING_VALID", &[platoon]));
    assert_eq!(ask(&mut w, armies, Value::float(1.0)), 0.0);
    assert_eq!(ask(&mut w, "GET_TOWN_PREVIOUS_OWNER", other), 1.0);
    let since = ask(&mut w, "GET_TIME_SINCE_CAPTURE", other);
    assert!(since > 0.0 && since < 400.0);
}

#[test]
fn scripts_stage_own_and_delete_platoons() {
    let mut w = world();
    let one = troop(&mut w, 5, 0.0, 5.0);
    let two = troop(&mut w, 65, 8.0, 5.0);
    let own = |w: &mut World, p: Value, side: f32| {
        named(w, "SET_PROPERTY", &[Value::int(22), p, Value::float(side)]);
    };
    own(&mut w, one, 1.0);
    own(&mut w, two, 0.0);
    assert_eq!((owner(&mut w, one), owner(&mut w, two)), (1.0, 0.0));
    // Finché sono da parte non combattono.
    named(&mut w, "MOVE_OBJECT_TO_LIMBO", &[two]);
    seconds(&mut w, 10.0);
    assert!(!is(&mut w, "GAME_PLATOON_FIGHTING", &[one]));
    let mut release = vec![two];
    release.extend([Value::float(0.0); 3]);
    release.push(Value::bool(false));
    named(&mut w, "RELEASE_OBJECT_FROM_LIMBO", &release);
    let charge = [Value::int(28), two, one];
    named(&mut w, "ADD_OBJECT_TO_FRONT_OF_PLATOON_QUEUE", &charge);
    seconds(&mut w, 5.0);
    assert!(is(&mut w, "GAME_PLATOON_FIGHTING", &[one]));
    // Cancellato il plotone, spariscono anche gli uomini.
    let kind = |w: &World| w.things().values().filter(|t| t.is_person()).count();
    let before = kind(&w);
    let left = size(&mut w, two) as usize;
    named(
        &mut w,
        "OBJECT_DELETE",
        &[two, Value::int(0), Value::float(0.0)],
    );
    assert_eq!(kind(&w), before - left);
    assert!(!is(&mut w, "THING_VALID", &[two]));
    seconds(&mut w, 1.0);
    assert!(!is(&mut w, "GAME_PLATOON_FIGHTING", &[one]));
}

/// Un muro lungo l'asse z a metà strada, con una porta in mezzo che appartiene alla città 7.
fn fortress() -> (World, Value, Value) {
    let (mut w, mine, _) = neighbours();
    w.owners.insert(7, 1);
    w.walls.lines = vec![
        vec![[60.0, -200.0], [60.0, 187.0]],
        vec![[60.0, 213.0], [60.0, 900.0]],
    ];
    let leaf = |z: f32| {
        (
            "m_norsegate_tech01".to_owned(),
            [60.0, 0.0, z, 1.0, 0.0, 1.0],
        )
    };
    let ends = [[60.0, 187.0], [60.0, 213.0]];
    let gate = bw2_world::walls::Gate::new(ends, Some(7), vec![leaf(195.0), leaf(205.0)]);
    w.walls.gates = vec![gate];
    let ours = troop(&mut w, 60, 30.0, 10.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    // Un oggetto che sta alla porta, come quello trovato dagli script.
    let mut at = [2, 33].map(Value::int).to_vec();
    at.extend([60.0, 0.0, 200.0].map(Value::float));
    let gatehouse = named(&mut w, "CREATE", &at).pop();
    (w, ours, gatehouse)
}

fn march(w: &mut World, platoon: Value, [x, z]: [f32; 2]) {
    let order = [
        Value::int(1),
        Value::float(x),
        Value::float(0.0),
        Value::float(z),
        platoon,
    ];
    named(w, "ADD_POSITION_TO_FRONT_OF_PLATOON_QUEUE", &order);
}

#[test]
fn soldiers_use_an_open_gate_instead_of_crossing_walls() {
    let (mut w, ours, gate) = fortress();
    named(&mut w, "SET_GATE_OPEN", &[gate]);
    assert!(is(&mut w, "IS_GATE_OPEN", &[gate]));
    seconds(&mut w, 1.0);
    let leaves = |w: &World| {
        let all = w.things().values();
        let all = all.filter(|t| t.mesh.as_deref() == Some("m_norsegate_tech01"));
        all.map(|t| t.facing).collect::<Vec<_>>()
    };
    assert_eq!(leaves(&w).len(), 2, "le ante si sono mosse");
    // La strada dritta passerebbe dal muro, lontano dalla porta.
    march(&mut w, ours, [90.0, 260.0]);
    let mut crossed = None;
    for _ in 0..200 {
        let before = w.things()[&ours.bits].position;
        seconds(&mut w, 1.0);
        let now = w.things()[&ours.bits].position;
        if before[0] < 60.0 && now[0] >= 60.0 {
            crossed = Some(now[2]);
        }
    }
    let z = crossed.expect("il plotone passa dall'altra parte");
    assert!((z - 200.0).abs() < 5.0, "passa a {z}");
    let end = w.things()[&ours.bits].position;
    assert!((end[0] - 90.0).hypot(end[2] - 260.0) < 5.0, "{end:?}");
}

#[test]
fn soldiers_break_a_closed_gate_and_owners_walk_through() {
    let (mut w, ours, gate) = fortress();
    march(&mut w, ours, [90.0, 200.0]);
    seconds(&mut w, 40.0);
    let at = w.things()[&ours.bits].position;
    assert!(at[0] < 58.0, "fermi davanti alla porta: {at:?}");
    assert!(!is(&mut w, "IS_GATE_OPEN", &[gate]));
    seconds(&mut w, 120.0);
    let at = w.things()[&ours.bits].position;
    assert!(at[0] > 85.0, "{at:?}");
    named(&mut w, "SET_GATE_CLOSE", &[gate]);
    assert!(
        is(&mut w, "IS_GATE_OPEN", &[gate]),
        "una porta sfondata non si chiude"
    );
    // Chi possiede la porta passa subito.
    let (mut w, ours, gate) = fortress();
    named(
        &mut w,
        "OBJECT_DELETE",
        &[ours, Value::int(0), Value::float(0.0)],
    );
    let guard = troop(&mut w, 80, 120.0, 5.0);
    march(&mut w, guard, [100.0, 300.0]);
    seconds(&mut w, 60.0);
    march(&mut w, guard, [20.0, 330.0]);
    seconds(&mut w, 150.0);
    let at = w.things()[&guard.bits].position;
    assert!(
        at[0] < 40.0 && !is(&mut w, "IS_GATE_OPEN", &[gate]),
        "{at:?}"
    );
}

#[test]
fn swords_do_not_reach_through_walls_but_arrows_do() {
    let (mut w, ours, _) = fortress();
    let hidden = troop(&mut w, 101, 68.0, 5.0);
    march(&mut w, ours, [50.0, 120.0]);
    march(&mut w, hidden, [70.0, 120.0]);
    seconds(&mut w, 60.0);
    assert!(!is(&mut w, "GAME_PLATOON_FIGHTING", &[ours]));
    let bow = bw2_world::battle::Soldier {
        attack: 0.5,
        defence: 0.1,
        health: 40.0,
        range: 70.0,
        sight: 80.0,
        next: 10.0,
    };
    w.soldiers = vec![bow; 120];
    seconds(&mut w, 10.0);
    assert!(is(&mut w, "GAME_PLATOON_FIGHTING", &[ours]));
    assert!(w.arrows().count() > 0);
}

#[test]
fn a_town_without_a_store_builds_with_its_own_stock() {
    let mut w = world();
    let mut centre = fixture(9, 0.0, 1.0);
    centre.town = Some(3);
    w.fixtures = vec![centre];
    w.player_town = Some(3);
    let menu = [1, 2, 1].map(Value::int);
    named(&mut w, "SET_BUILD_MENU_OVERRIDE", &menu);
    let town = named(&mut w, "GET_TOWN_WITH_ID", &[Value::float(3.0)]).pop();
    let add = [Value::int(1), Value::float(400.0), town];
    named(&mut w, "ADD_RESOURCE", &add);
    let p = villager(&mut w, 1.0);
    named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
    named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
    plan(&mut w, 0.0, 30.0);
    w.start_building();
    seconds(&mut w, 1200.0);
    assert_eq!(houses(&mut w, town, 1.0), 1.0);
    assert!((stored(&mut w, 1, town) - 80.0).abs() < 1.0);
    // Il primo Magazzino si prende ciò che è rimasto.
    let pit = integers(&mut w, CREATE, &[2, 7], &[50.0, 0.0, 0.0]).pop();
    w.found(pit.bits, 7, 3);
    assert!((stored(&mut w, 1, town) - 80.0).abs() < 1.0);
    assert!((stored(&mut w, 1, pit) - 80.0).abs() < 1.0);
}

#[test]
fn a_ranged_armoury_recruits_archers() {
    let (mut w, mine, pit) = capital(0.0);
    let armoury = integers(&mut w, CREATE, &[2, 16], &[40.0, 0.0, 0.0]).pop();
    w.found(armoury.bits, 16, 3);
    seconds(&mut w, 0.2);
    let roof = banner_near(&mut w, 40.0, 0.0);
    let mesh = w.things()[&roof.bits].mesh.clone();
    assert_eq!(mesh.as_deref(), Some("m_bannergreekranged"));
    for i in 0..10 {
        w.settle(22 + i % 2, false, [20.0 + i as f32, 12.0], Some(3));
    }
    let ore = [Value::int(2), Value::float(600.0), pit];
    named(&mut w, "ADD_RESOURCE", &ore);
    click(&mut w, Some(roof.bits), 40.0, 0.0);
    click(&mut w, None, 60.0, 20.0);
    seconds(&mut w, 120.0);
    let ask = [Value::int(1), mine, Value::int(0)];
    let men = named(&mut w, "GET_PLATOON_OF_TYPE_IN_TOWN", &ask).pop();
    assert_ne!(men.bits, 0);
    let bows = |t: &&bw2_world::Thing| t.tool.is_some_and(|a| a.contains("bow"));
    assert_eq!(w.things().values().filter(bows).count(), 10);
}

#[test]
fn a_town_builds_what_the_map_had_planned() {
    let (mut w, mine, pit) = capital(0.0);
    let p = villager(&mut w, 1.0);
    named(&mut w, "FLOCK_ATTACH", &[p, mine, Value::int(0)]);
    named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
    let plan = |x| {
        let mut f = fixture(2, x, 0.0);
        (f.town, f.building) = (Some(3), Some(1));
        f
    };
    w.plans = vec![(1, plan(30.0)), (2, plan(45.0))];
    let count = |w: &mut World, name| named(w, name, &[Value::int(1), mine]).pop().as_f32();
    let built = count(&mut w, "GET_NUMBER_BUILT_IN_TOWN");
    assert_eq!(count(&mut w, "GET_NUMBER_UNBUILT_IN_TOWN"), 0.0);
    let begin = |w: &mut World, group| {
        let ask = [mine, Value::int(1), Value::float(group)];
        named(w, "BUILD_BUILDING_OF_TYPE_IN_GROUP", &ask).pop()
    };
    let site = begin(&mut w, 2.0);
    assert_eq!(w.things()[&site.bits].position[0], 45.0);
    assert_eq!(begin(&mut w, 2.0).bits, 0, "il gruppo è finito");
    assert_eq!(count(&mut w, "GET_NUMBER_UNBUILT_IN_TOWN"), 1.0);
    let wood = [Value::int(1), Value::float(1000.0), pit];
    named(&mut w, "ADD_RESOURCE", &wood);
    seconds(&mut w, 4000.0);
    assert_eq!(count(&mut w, "GET_NUMBER_BUILT_IN_TOWN"), built + 1.0);
    assert_eq!(count(&mut w, "GET_NUMBER_UNBUILT_IN_TOWN"), 0.0);
}

#[test]
fn a_town_tells_its_size_and_history() {
    let (mut w, mine, other) = neighbours();
    let ask = |w: &mut World, name, town| named(w, name, &[town]).pop().as_f32();
    w.settlements.insert(7);
    assert!(is(&mut w, "IS_TOWN_SETTLEMENT", &[other]));
    assert!(!is(&mut w, "IS_TOWN_SETTLEMENT", &[mine]));
    assert_eq!(ask(&mut w, "OBJECT_CAPACITY", other), 40.0);
    assert_eq!(ask(&mut w, "GET_TOWN_PREVIOUS_OWNER", other), 7.0);
    assert_eq!(ask(&mut w, "GET_TIME_SINCE_MIGRATION_STARTED", other), 0.0);
    named(&mut w, "START_MIGRATION", &[other, mine]);
    seconds(&mut w, 310.0);
    let started = ask(&mut w, "GET_TIME_SINCE_MIGRATION_STARTED", other);
    let arrived = ask(&mut w, "GET_TIME_SINCE_MIGRATION_ARRIVED", other);
    assert!(started > 300.0 && arrived > 0.0 && arrived < started);
    assert_eq!(ask(&mut w, "GET_TOTAL_MIGRATIONS_ACCPETED", mine), 0.0);
}

#[test]
fn a_single_pair_of_towns_can_be_kept_apart() {
    let (mut w, mine, other) = neighbours();
    let near = [other, mine, Value::float(-10.0)];
    named(&mut w, "SET_THRESHOLD", &near);
    let any = [Value::int(1), other];
    named(&mut w, "SET_TOWN_CAN_MIGRATE_TO_ANY", &any);
    let mut leaves = |can: i32| {
        named(&mut w, "TOWN_CAN_MIGRATE", &[Value::int(can), other, mine]);
        seconds(&mut w, 11.0);
        let flag = named(&mut w, "MIGRATION_IN_PROGRESS", &[other, mine]).pop();
        flag.bits != 0
    };
    assert!(!leaves(0));
    assert!(leaves(1));
}

#[test]
fn scripts_add_people_of_a_tribe() {
    let mut w = world();
    let at = [5.0, 0.0, 6.0].map(Value::float);
    let ask = [&[Value::int(1)], &at[..]].concat();
    for _ in 0..20 {
        let who = named(&mut w, "CREATE_RANDOM_VILLAGER_OF_TRIBE", &ask).pop();
        let t = &w.things()[&who.bits];
        assert_eq!((t.kind, t.sub_kind / 7), (4, 1));
    }
}

fn catapult(w: &mut World, town: Value, x: f32, z: f32) -> Value {
    let mut ask = vec![Value::int(0), town];
    ask.extend([x, 0.0, z].map(Value::float));
    named(w, "CREATE_SIEGE_WEAPON", &ask).pop()
}

fn raze(w: &mut World, engine: Value, action: i32, target: Value) {
    let ask = [Value::int(action), target, engine];
    named(w, "ADD_OBJECT_TO_SIEGE_WEAPON_QUEUE", &ask);
}

fn tasks(w: &mut World, engine: Value) -> f32 {
    let ask = [engine];
    named(w, "GET_SIZE_OF_PLATOON_ACTION_QUEUE", &ask)
        .pop()
        .as_f32()
}

#[test]
fn a_catapult_opens_a_way_through_the_walls() {
    let (mut w, ours, gatehouse) = fortress();
    let part = (
        "m_norsewallfull".to_owned(),
        [60.0, 0.0, 0.0, 1.0, 1.0, 0.0],
    );
    w.walls.blocks = vec![bw2_world::walls::Block::new(part.clone())];
    let mine = named(&mut w, "GET_TOWN_WITH_ID", &[Value::float(3.0)]).pop();
    let across = [
        ours,
        Value::float(90.0),
        Value::float(0.0),
        Value::float(0.0),
    ];
    assert!(!is(&mut w, "OBJECT_CAN_NAV_TO_POS", &across));
    let near = [62.0, 0.0, 1.0, 15.0].map(Value::float);
    let wall = named(&mut w, "GET_NEARBY_WALL_SEGMENT", &near).pop();
    assert!(is(&mut w, "THING_VALID", &[wall]));
    let engine = catapult(&mut w, mine, 0.0, 30.0);
    raze(&mut w, engine, 7, wall);
    let on = [engine, Value::int(7), wall];
    assert!(is(&mut w, "SIEGE_WEAPON_CURRENT_ACTION_IS_OBJECT", &on));
    seconds(&mut w, 60.0);
    assert!(!is(&mut w, "THING_VALID", &[wall]), "il muro è caduto");
    assert!(w.taken().contains(&part));
    assert_eq!(tasks(&mut w, engine), 0.0);
    assert!(is(&mut w, "OBJECT_CAN_NAV_TO_POS", &across));
    // Con un posto si tira una volta sola.
    for _ in 0..5 {
        let mut ask = vec![Value::int(5)];
        ask.extend([60.0, 0.0, 200.0].map(Value::float));
        ask.push(engine);
        named(&mut w, "ADD_POSITION_TO_SIEGE_WEAPON_QUEUE", &ask);
    }
    assert!(!is(&mut w, "IS_GATE_OPEN", &[gatehouse]));
    seconds(&mut w, 200.0);
    assert_eq!(tasks(&mut w, engine), 0.0);
    assert!(is(&mut w, "IS_GATE_OPEN", &[gatehouse]));
}

#[test]
fn a_catapult_razes_enemy_buildings_only() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let mut house = fixture(2, 0.0, 1.0);
    (house.town, house.building) = (Some(7), Some(1));
    house.position = [20.0, 0.0, 310.0];
    let part = house.parts[0].clone();
    w.fixtures.push(house);
    let homes = [Value::int(1), other];
    let count = |w: &mut World| named(w, "GET_NUMBER_BUILT_IN_TOWN", &homes).pop().as_f32();
    assert_eq!(count(&mut w), 1.0);
    let engine = catapult(&mut w, mine, 0.0, 40.0);
    raze(&mut w, engine, 4, other);
    raze(&mut w, engine, 4, mine);
    seconds(&mut w, 30.0);
    assert_eq!(count(&mut w), 1.0, "deve ancora arrivare a tiro");
    seconds(&mut w, 300.0);
    assert_eq!(count(&mut w), 0.0);
    assert!(w.taken().contains(&part));
    assert!(is(&mut w, "THING_VALID", &[other]), "il Centro resta");
    assert_eq!(tasks(&mut w, engine), 0.0);
}

#[test]
fn soldiers_and_catapults_can_destroy_each_other() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let engine = catapult(&mut w, other, 0.0, 260.0);
    let player = |w: &mut World, name, side: f32| {
        let ask = [side, 0.0, 0.0, 260.0, 50.0].map(Value::float);
        named(w, name, &ask).pop().bits
    };
    let near = "GET_SIEGE_WEAPON_OF_PLAYER_NEAR_POSITION_IN_RADIUS";
    assert_eq!(player(&mut w, near, 1.0), engine.bits);
    assert_eq!(player(&mut w, near, 0.0), 0);
    let ours = troop(&mut w, 60, 0.0, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    let before = size(&mut w, ours);
    seconds(&mut w, 40.0);
    assert!(size(&mut w, ours) < before, "i massi feriscono");
    // Chi le arriva addosso la fa a pezzi.
    let quiet = [Value::int(0), engine];
    named(&mut w, "ENABLE_DISABLE_SIEGE_WEAPON_AUTO_ATTACK", &quiet);
    let more = troop(&mut w, 60, 5.0, 40.0);
    named(&mut w, "FLOCK_ATTACH", &[more, mine, Value::int(0)]);
    // Basta fermarsi a un passo: chi la vede la attacca.
    march(&mut w, more, [0.0, 245.0]);
    seconds(&mut w, 120.0);
    assert!(!is(&mut w, "THING_VALID", &[engine]));
}

#[test]
fn platoons_merge_into_one() {
    let (mut w, mine, _) = neighbours();
    let one = troop(&mut w, 60, 0.0, 50.0);
    let two = troop(&mut w, 60, 20.0, 50.0);
    for p in [one, two] {
        named(&mut w, "FLOCK_ATTACH", &[p, mine, Value::int(0)]);
    }
    let all = size(&mut w, one) + size(&mut w, two);
    let ask = "GET_SOLDIERS_IN_TOWN";
    assert_eq!(named(&mut w, ask, &[mine]).pop().as_f32(), all);
    named(&mut w, "MERGE_PLATOON_INTO_PLATOON", &[two, one]);
    assert_eq!(size(&mut w, one), all);
    assert!(!is(&mut w, "THING_VALID", &[two]));
    assert_eq!(named(&mut w, ask, &[mine]).pop().as_f32(), all);
    seconds(&mut w, 30.0);
    assert!(!is(&mut w, "IS_FIGHTING", &[one]));
}

#[test]
fn a_workshop_builds_a_catapult_for_the_player() {
    let (mut w, _, pit) = capital(600.0);
    let shop = integers(&mut w, CREATE, &[2, 17], &[40.0, 0.0, 0.0]).pop();
    w.found(shop.bits, 17, 3);
    seconds(&mut w, 0.2);
    let roof = banner_near(&mut w, 40.0, 0.0);
    let near = [0.0, 60.0, 0.0, 30.0, 60.0].map(Value::float);
    let find = "GET_SIEGE_WEAPON_OF_PLAYER_NEAR_POSITION_IN_RADIUS";
    let order = |w: &mut World| {
        click(w, Some(roof.bits), 40.0, 0.0);
        click(w, None, 60.0, 30.0);
        named(w, find, &near).pop()
    };
    assert_eq!(order(&mut w).bits, 0, "manca il minerale");
    let ore = [Value::int(2), Value::float(600.0), pit];
    named(&mut w, "ADD_RESOURCE", &ore);
    let engine = order(&mut w);
    assert!(is(&mut w, "THING_VALID", &[engine]));
    assert_eq!(stored(&mut w, 1, pit), 100.0);
    seconds(&mut w, 60.0);
    let at = w.things()[&engine.bits].position;
    assert!((at[0] - 60.0).hypot(at[2] - 30.0) < 3.0, "{at:?}");
}

#[test]
fn soldiers_are_recruited_among_the_idle_first() {
    let (mut w, town, pit) = capital(0.0);
    let armoury = integers(&mut w, CREATE, &[2, 15], &[40.0, 0.0, 0.0]).pop();
    w.found(armoury.bits, 15, 3);
    let ore = [Value::int(2), Value::float(600.0), pit];
    named(&mut w, "ADD_RESOURCE", &ore);
    // Chi coltiva è vicino all'Armeria, gli altri lontani.
    let farmer = villager(&mut w, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[farmer, town, Value::int(0)]);
    drop_at(&mut w, farmer, 20.0);
    assert_eq!(farmers(&mut w, town), 1.0);
    for i in 0..20 {
        w.settle(22 + i % 2, false, [i as f32, 90.0], Some(3));
    }
    seconds(&mut w, 0.2);
    let roof = banner_near(&mut w, 40.0, 0.0);
    click(&mut w, Some(roof.bits), 40.0, 0.0);
    click(&mut w, None, 60.0, 20.0);
    let ask = [Value::int(0), town, Value::int(0)];
    let men = named(&mut w, "GET_PLATOON_OF_TYPE_IN_TOWN", &ask).pop();
    assert_eq!(size(&mut w, men), 20.0);
    assert_eq!(farmers(&mut w, town), 1.0);
}

#[test]
fn a_platoon_reaches_its_target_even_if_others_destroy_it() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let engine = catapult(&mut w, other, 0.0, 330.0);
    let quiet = [Value::int(0), engine];
    named(&mut w, "ENABLE_DISABLE_SIEGE_WEAPON_AUTO_ATTACK", &quiet);
    let ours = troop(&mut w, 60, 0.0, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    let flag = banner_near(&mut w, 0.0, 200.0);
    click(&mut w, Some(flag.bits), 0.0, 200.0);
    click(&mut w, None, 0.0, 330.0);
    seconds(&mut w, 1.0);
    assert!(is(&mut w, "OBJECT_IS_MOVING", &[ours]));
    named(&mut w, "OBJECT_DELETE", &[engine, Value::ZERO, Value::ZERO]);
    assert!(!is(&mut w, "THING_VALID", &[engine]));
    seconds(&mut w, 120.0);
    let [x, _, z] = w.things()[&ours.bits].position;
    assert!(x.hypot(z - 330.0) < 5.0, "{x} {z}");
}

#[test]
fn a_platoon_splits_changes_town_and_ignores_the_player() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let whole = troop(&mut w, 80, 0.0, 30.0);
    named(&mut w, "FLOCK_ATTACH", &[whole, other, Value::int(0)]);
    let part = |w: &mut World, count: f32| {
        let ask = [Value::float(count), whole];
        named(w, "SPLIT_PLATOON_FROM_PLATOON", &ask).pop()
    };
    assert_eq!(part(&mut w, 30.0).bits, 0, "non può restare vuoto");
    let scouts = part(&mut w, 12.0);
    assert_eq!((size(&mut w, whole), size(&mut w, scouts)), (18.0, 12.0));
    assert_eq!(owner(&mut w, scouts), 1.0);
    // Va dove gli si dice, da solo.
    let place = |x: f32| [Value::float(x), Value::float(0.0), Value::float(200.0)];
    let goes = |w: &mut World, x: f32| {
        let [a, b, c] = place(x);
        is(
            w,
            "PLATOON_CURRENT_ACTION_IS_POS",
            &[scouts, Value::int(1), a, b, c],
        )
    };
    assert!(!goes(&mut w, 60.0));
    let [a, b, c] = place(60.0);
    let order = [Value::int(1), a, b, c, scouts];
    named(&mut w, "ADD_POSITION_TO_PLATOON_QUEUE", &order);
    assert!(goes(&mut w, 60.0) && !goes(&mut w, 50.0));
    let still = w.things()[&whole.bits].position;
    seconds(&mut w, 60.0);
    let at = |w: &World, p: Value| w.things()[&p.bits].position;
    assert!((at(&w, scouts)[0] - 60.0).abs() < 4.0);
    assert!((at(&w, whole)[0] - still[0]).abs() < 8.0);
    // Chi deve lasciar stare chi gioca non lo attacca.
    for p in [whole, scouts] {
        let calm = [Value::int(0), p];
        named(
            &mut w,
            "ENABLE_DISABLE_PLATOON_RESPOND_TO_PLAYER_ARMIES",
            &calm,
        );
    }
    let ours = troop(&mut w, 60, 60.0, 5.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    let calm = [Value::int(0), ours];
    named(
        &mut w,
        "SET_PLATOON_RESPONSE_TO_LOCAL_PLATOON_ATTACK",
        &calm,
    );
    seconds(&mut w, 20.0);
    assert_eq!(size(&mut w, ours), 5.0);
    let react = [Value::int(1), scouts];
    named(
        &mut w,
        "ENABLE_DISABLE_PLATOON_RESPOND_TO_PLAYER_ARMIES",
        &react,
    );
    seconds(&mut w, 40.0);
    assert!(!is(&mut w, "THING_VALID", &[ours]));
    // Tutti i plotoni di una città passano a un'altra.
    let soldiers = |w: &mut World, town| named(w, "GET_SOLDIERS_IN_TOWN", &[town]).pop().as_f32();
    let all = soldiers(&mut w, other);
    assert!(all > 18.0);
    named(&mut w, "SET_PLATOONS_OF_TOWN_TO_TOWN", &[other, mine]);
    assert_eq!(
        (soldiers(&mut w, other), soldiers(&mut w, mine)),
        (0.0, all)
    );
    assert_eq!(owner(&mut w, whole), 0.0);
}

#[test]
fn dragging_from_the_tent_makes_a_bigger_platoon_and_small_ones_merge() {
    let (mut w, town, pit) = capital(0.0);
    let armoury = integers(&mut w, CREATE, &[2, 15], &[40.0, 0.0, 0.0]).pop();
    w.found(armoury.bits, 15, 3);
    seconds(&mut w, 0.2);
    let roof = banner_near(&mut w, 40.0, 0.0);
    for i in 0..70 {
        w.settle(22 + i % 2, false, [20.0 + (i % 20) as f32, 12.0], Some(3));
    }
    let ore = [Value::int(2), Value::float(2000.0), pit];
    named(&mut w, "ADD_RESOURCE", &ore);
    let soldiers = |w: &mut World| named(w, "GET_SOLDIERS_IN_TOWN", &[town]).pop().as_f32();
    // Si pianta la tenda, si tiene premuto e ci si allontana.
    click(&mut w, Some(roof.bits), 40.0, 0.0);
    point(&mut w, 60.0, 40.0);
    w.press(None);
    assert_eq!(w.drafting(), Some(0));
    point(&mut w, 60.0, 42.0);
    assert_eq!(w.drafting(), Some(20));
    point(&mut w, 60.0, 47.5);
    assert_eq!(w.drafting(), Some(40));
    assert_eq!(soldiers(&mut w), 0.0, "si recluta lasciando il tasto");
    w.let_go(false);
    assert_eq!((soldiers(&mut w), w.drafting()), (40.0, None));
    assert_eq!(stored(&mut w, 2, pit), 1000.0);
    // Non più di quanti ce ne sono.
    click(&mut w, Some(roof.bits), 40.0, 0.0);
    point(&mut w, 90.0, 40.0);
    w.press(None);
    point(&mut w, 90.0, 140.0);
    assert_eq!(w.drafting(), Some(30));
    w.let_go(false);
    seconds(&mut w, 150.0);
    assert_eq!(soldiers(&mut w), 70.0);
    // La bandiera di uno lasciata sulla bandiera dell'altro li unisce.
    let count = |w: &mut World| {
        let ask = "GET_NUM_OF_PLATOONS_OF_PLAYER";
        named(w, ask, &[Value::float(0.0)]).pop().as_f32()
    };
    assert_eq!(count(&mut w), 2.0);
    let (a, b) = (
        banner_near(&mut w, 60.0, 40.0),
        banner_near(&mut w, 90.0, 40.0),
    );
    assert_ne!(a.bits, b.bits);
    click(&mut w, Some(a.bits), 60.0, 40.0);
    w.hand.over = Some(b.bits);
    click(&mut w, None, 90.0, 40.0);
    seconds(&mut w, 40.0);
    assert_eq!((count(&mut w), soldiers(&mut w)), (1.0, 70.0));
}

#[test]
fn a_miner_digs_until_the_lode_is_empty() {
    let (mut w, town, pit) = capital(0.0);
    w.lodes = vec![([60.0, 0.0], Some(60.0))];
    let p = villager(&mut w, 1.0);
    named(&mut w, "FLOCK_ATTACH", &[p, town, Value::int(0)]);
    named(&mut w, "RELEASE_FROM_SCRIPT", &[p]);
    let trade = |w: &mut World| named(w, "GET_DISCIPLE_TYPE", &[p]).pop().bits;
    let before = stored(&mut w, 2, pit);
    drop_at(&mut w, p, 56.0);
    assert_eq!(trade(&mut w), 3);
    seconds(&mut w, 400.0);
    assert_eq!(stored(&mut w, 2, pit) - before, 60.0);
    assert_eq!((w.lodes[0].1, trade(&mut w)), (Some(0.0), 0));
}

#[test]
fn what_burns_dies_unless_a_script_forbids_it() {
    let mut w = world();
    let men: Vec<Value> = (0..3)
        .map(|i| person(&mut w, [i as f32 * 20.0, 0.0, 0.0]))
        .collect();
    named(&mut w, "SET_SET_ON_FIRE", &[Value::int(0), men[1]]);
    named(&mut w, "SET_HURT_BY_FIRE", &[Value::int(0), men[2]]);
    for &m in &men {
        named(
            &mut w,
            "SET_ON_FIRE",
            &[Value::int(1), m, Value::float(1.0)],
        );
    }
    let lit = |w: &mut World, m| named(w, "IS_ON_FIRE", &[m]).pop().bits != 0;
    assert!(lit(&mut w, men[0]));
    assert!(!lit(&mut w, men[1]));
    assert!(lit(&mut w, men[2]));
    let health = |w: &mut World, m| named(w, "GET_PROPERTY", &[Value::int(1), m]).pop().as_f32();
    (0..50).for_each(|_| w.advance(0.1));
    let half = health(&mut w, men[0]);
    assert!((0.3..0.7).contains(&half), "{half}");
    assert!(health(&mut w, men[1]) > 0.99);
    assert!(health(&mut w, men[2]) > 0.99);
    // Si spegne quando lo dice uno script.
    named(
        &mut w,
        "SET_ON_FIRE",
        &[Value::int(0), men[2], Value::float(1.0)],
    );
    assert!(!lit(&mut w, men[2]));
}

#[test]
fn lava_burns_who_stands_in_it() {
    let mut w = world();
    let inside = person(&mut w, [2.0, 0.0, 0.0]);
    let outside = person(&mut w, [9.0, 0.0, 0.0]);
    named(
        &mut w,
        "SET_LAVA_PUDDLE",
        &floats(&[0.0, 0.0, 0.0, 10.0, 1.0]),
    );
    w.advance(0.1);
    assert!(named(&mut w, "IS_ON_FIRE", &[inside]).pop().bits != 0);
    assert!(named(&mut w, "IS_ON_FIRE", &[outside]).pop().bits == 0);
}

#[test]
fn a_platoon_told_to_face_somewhere_turns_without_marching() {
    let mut w = world();
    let p = troop(&mut w, 65, 0.0, 5.0);
    let before = w.things()[&p.bits].position;
    let order = [
        Value::int(38),
        Value::float(0.0),
        Value::float(0.0),
        Value::float(300.0),
        p,
    ];
    named(&mut w, "ADD_POSITION_TO_PLATOON_QUEUE", &order);
    seconds(&mut w, 30.0);
    let now = w.things()[&p.bits].position;
    assert!(
        (now[0] - before[0]).abs() < 3.0 && (now[2] - before[2]).abs() < 3.0,
        "{before:?} {now:?}"
    );
    assert!(is(&mut w, "IS_PLATOON_IDLE", &[p]), "l'ordine è eseguito");
}

#[test]
fn a_platoon_sent_to_attack_a_town_drops_its_orders_and_takes_it() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    let ours = troop(&mut w, 60, 0.0, 20.0);
    named(&mut w, "FLOCK_ATTACH", &[ours, mine, Value::int(0)]);
    let far = [1.0, 0.0, 900.0].map(Value::float);
    let go = [Value::int(1), far[0], far[1], far[2], ours];
    named(&mut w, "ADD_POSITION_TO_PLATOON_QUEUE", &go);
    for _ in 0..3 {
        // Gli script lo ripetono: non deve ripartire da capo né riempire la coda.
        let attack = [ours, other, Value::float(0.8), Value::int(1)];
        named(&mut w, "OBJECT_ATTACK_OBJECT", &attack);
        seconds(&mut w, 1.0);
    }
    let ask = "GET_SIZE_OF_PLATOON_ACTION_QUEUE";
    assert_eq!(named(&mut w, ask, &[ours]).pop().as_f32(), 1.0);
    seconds(&mut w, 400.0);
    assert_eq!((owner(&mut w, other), status(&mut w, other)), (0.0, 5));
}

#[test]
fn enemy_towns_surrender_when_the_land_is_won() {
    let (mut w, mine, other) = neighbours();
    w.owners.insert(7, 1);
    named(&mut w, "CAPTURE_ALL_ENEMY_TOWNS", &[mine]);
    assert_eq!(owner(&mut w, other), 0.0);
    assert_ne!(status(&mut w, other), 5, "non risulta presa con la forza");
}
