// A separate, in-memory collection for the first visit. It never invokes
// Manager, reads an AVD or persists an instance.
use crate::{manager::Outcome, model::*};

pub fn inventory() -> Inventory {
    let engine = Engine {
        kind: "next".into(),
        known: true,
        boot: true,
        resume: true,
        memory_choices: vec![1024, 1536, 2048, 3072, 4096, 6144],
        cpu_choices: vec![1, 2, 4, 6],
        fps_choices: vec![
            15, 30, 60, 75, 90, 100, 120, 144, 165, 180, 200, 240, 280, 300, 360, 480, 500,
        ],
        default_memory_mb: 4096,
        default_cpu: 4,
        default_fps: 60,
    };
    let instances = [
        ("主力机", 4, 4096, 60, 1080),
        ("性能测试", 6, 6144, 120, 1080),
        ("轻量实例", 2, 2048, 30, 720),
    ]
    .into_iter()
    .enumerate()
    .map(|(n, (name, cpu, memory_mb, fps, resolution))| {
        let profile = Profile {
            cpu,
            memory_mb,
            fps,
            resolution,
            ..engine.defaults()
        };
        let mut i = example(n as Id + 1, name.to_owned(), profile, engine.clone());
        if n == 1 {
            i.running = true;
            i.status = "online".into();
        }
        i
    })
    .collect();
    Inventory {
        engines: vec![engine],
        instances,
        ..Default::default()
    }
}

fn example(index: Id, title: String, config: Profile, engine_caps: Engine) -> Instance {
    Instance {
        index,
        title,
        config,
        engine_caps,
        name: format!("mas_{index}"),
        engine: "next".into(),
        status: "offline".into(),
        running: false,
        window: false,
        busy: String::new(),
        creation_error: String::new(),
        creation_progress: 0,
        boot_progress: 0,
        adb_address: String::new(),
        serial: String::new(),
        started_at: String::new(),
        pid: 0,
    }
}

pub fn apply(list: &mut Inventory, action: &Action, t: Translate) -> Result<Outcome, String> {
    let mut selected = action.id();
    let mut next_boot = false;
    match action {
        Action::Create(form) => {
            let id = list
                .free_slot()
                .ok_or(t("演示实例已满。", "No demo slots left."))?;
            let engine = list
                .engine()
                .ok_or(t("缺少 Next 引擎。", "Next is unavailable."))?
                .clone();
            let mut profile = form.profile.clone();
            if form.storage > 0 {
                profile.data_partition_gb = form.storage;
                profile.data_disk_mode = "manual".into();
            }
            list.instances
                .push(example(id, form.title.clone(), profile, engine));
            selected = Some(id);
        }
        Action::Delete(id) => list.instances.retain(|i| i.index != *id),
        Action::Game(_, _)
        | Action::Install(_, _)
        | Action::Open(_)
        | Action::Window(_, _)
        | Action::Settings(_) => {
            return Err(t("请先连接实际工作区。", "Connect a workspace first.").into());
        }
        _ => {
            let i = list
                .instances
                .iter_mut()
                .find(|i| Some(i.index) == selected)
                .ok_or(t("找不到该实例。", "Instance not found."))?;
            if let Action::Edit(_, form) = action {
                i.title.clone_from(&form.title);
                i.config.clone_from(&form.profile);
                next_boot = i.running;
            } else {
                i.running = matches!(action, Action::Start(_));
                i.status = if i.running { "online" } else { "offline" }.into();
            }
        }
    }
    Ok(Outcome {
        selected,
        next_boot,
        guest: None,
    })
}

pub fn environment() -> (Check, Usage) {
    let rows = [
        ("path", "ModAVD"),
        ("ports", "20000–20092"),
        (
            "components",
            "Platform Tools  ·  Android 17  ·  Emulator SDK",
        ),
        ("emulator", "Next 37.1.11"),
        ("acceleration", "Hypervisor.framework"),
        ("vulkan", "Metal"),
        ("disk", "128 GB"),
        ("guest-architecture", "Apple Silicon  /  arm64-v8a"),
    ];
    let items = rows
        .into_iter()
        .map(|(id, reason)| CheckItem {
            id: id.into(),
            title: String::new(),
            ok: Some(true),
            blocking: true,
            reason: reason.into(),
            advice: String::new(),
        })
        .collect();
    let components = [
        ("emulator", "37.1.11"),
        ("emulator-sdk", "37.3.10"),
        ("platform-tools", "37.0.1"),
        ("system-image", "7"),
    ]
    .into_iter()
    .map(|(id, version)| ComponentInfo {
        id: id.into(),
        name: String::new(),
        installed: true,
        optional: false,
        version: version.into(),
    })
    .collect();
    let unit = 1 << 28;
    let usage = Usage {
        total_bytes: 73 * unit,
        free_bytes: Some(128 << 30),
        instances_bytes: 48 * unit,
        components_bytes: 19 * unit,
        cache_bytes: 4 * unit,
        logs_bytes: unit,
        other_bytes: unit,
        ..Default::default()
    };
    (
        Check {
            ready: true,
            items,
            components,
            engines: vec![],
        },
        usage,
    )
}
