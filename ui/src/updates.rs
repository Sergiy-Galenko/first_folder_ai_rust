use super::*;

#[derive(Clone, Default)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Checked(UpdateInfo),
    Downloading {
        version: String,
        size: u64,
        stopping: bool,
    },
    Saved {
        path: String,
        installer: bool,
    },
    Error(String),
}

thread_local! {
    static PHASE: ArcRwSignal<Phase>=ArcRwSignal::new(Phase::Idle);
    static RECEIVED: ArcRwSignal<u64>=ArcRwSignal::new(0);
}
fn set(state: Phase) {
    PHASE.with(|s| s.set(state));
}
fn busy() -> bool {
    PHASE.with(|s| s.with_untracked(|p| matches!(p, Phase::Checking | Phase::Downloading { .. })))
}
pub fn open() {
    if saved_path().is_none() {
        check();
    }
}
pub fn saved_path() -> Option<String> {
    PHASE.with(|s| {
        s.with_untracked(|p| match p {
            Phase::Saved { path, .. } => Some(path.clone()),
            _ => None,
        })
    })
}
pub fn check() {
    if busy() {
        return;
    }
    set(Phase::Checking);
    spawn_local(async {
        set(match call(Request::CheckUpdate).await {
            Ok(info) => Phase::Checked(info),
            Err(e) => Phase::Error(e),
        });
    });
}
pub fn download(index: usize) {
    let Phase::Checked(info) = PHASE.with(|s| s.get_untracked()) else {
        return;
    };
    let Some(file) = info.files.get(index).cloned() else {
        return;
    };
    RECEIVED.with(|s| s.set(0));
    set(Phase::Downloading {
        version: info.version.clone(),
        size: file.size,
        stopping: false,
    });
    spawn_local(async move {
        let poll = gloo_timers::callback::Interval::new(350, || {
            spawn_local(async {
                if let Ok(n) = call::<u64>(Request::UpdateProgress).await
                    && busy()
                {
                    RECEIVED.with(|s| s.update(|v| *v = (*v).max(n)));
                }
            });
        });
        let result = call(Request::DownloadUpdate {
            version: info.version,
            sha256: file.sha256,
        })
        .await;
        drop(poll);
        set(match result {
            Ok(path) => Phase::Saved {
                path,
                installer: file.installer,
            },
            Err(e) => Phase::Error(e),
        });
    });
}
pub fn install(index: usize) {
    let Phase::Checked(info) = PHASE.with(|s| s.get_untracked()) else {
        return;
    };
    let Some(file) = info.files.get(index).cloned() else {
        return;
    };
    RECEIVED.with(|s| s.set(0));
    set(Phase::Downloading {
        version: info.version.clone(),
        size: file.size,
        stopping: false,
    });
    spawn_local(async move {
        let poll = gloo_timers::callback::Interval::new(350, || {
            spawn_local(async {
                if let Ok(n) = call::<u64>(Request::UpdateProgress).await
                    && busy()
                {
                    RECEIVED.with(|s| s.update(|v| *v = (*v).max(n)));
                }
            });
        });
        let result = call::<String>(Request::InstallUpdate {
            version: info.version,
            sha256: file.sha256,
        })
        .await;
        drop(poll);
        if let Err(e) = result {
            set(Phase::Error(e));
        }
    });
}
pub fn cancel() {
    if let Phase::Downloading {
        stopping: false, ..
    } = PHASE.with(|s| s.get_untracked())
    {
        PHASE.with(|s| {
            s.update(|p| {
                if let Phase::Downloading { stopping, .. } = p {
                    *stopping = true;
                }
            })
        });
        fire(Request::CancelUpdate);
    }
}
pub fn button(a: &App) -> AnyView {
    let (key, title) = PHASE.with(|s| {
        s.with(|p| match p {
            Phase::Checking => ("refresh-cw", "Перевіряємо…|Checking…"),
            Phase::Downloading { .. } => ("download", "Завантаження…|Downloading…"),
            Phase::Saved { .. } => ("check", "Оновлення готове|Update downloaded"),
            _ => ("refresh-cw", "Перевірити оновлення|Check for updates"),
        })
    });
    btn("updates", key, a.tr(title), true)
}
fn action_button(a: &App, cmd: &str, key: &str, title: &str) -> AnyView {
    view!{<button class="primary" data-act=cmd.to_string()>{icon(key)}{a.tr(title).to_string()}</button>}.into_any()
}
pub fn panel(a: &App) -> AnyView {
    let tr = |s: &str| a.tr(s).to_string();
    let again = || {
        btn(
            "check-update",
            "refresh-cw",
            a.tr("Перевірити ще раз|Check again"),
            true,
        )
    };
    let body=match PHASE.with(|s|s.get()){
        Phase::Idle|Phase::Checking=>view!{
            <div class="line checking">{icon("refresh-cw")}{tr("Перевіряємо останній стабільний реліз на GitHub…|Checking the latest stable GitHub release…")}</div>
        }.into_any(),
        Phase::Checked(info) if !info.newer=>view!{
            <div class="line update-ok">{icon("check")}{tr("Новіших версій немає|No newer version available")}</div>
            <p>{format!("{} · {}",tr("Остання версія на GitHub|Latest on GitHub"),info.version)}</p>
            {again()}
        }.into_any(),
        Phase::Checked(info)=>view!{
            <strong>{format!("{} {}",tr("Доступна версія|Available version"),info.version)}</strong>
            {if info.files.is_empty(){
                view!{<p>{tr("У релізі ще немає EXE з контрольною сумою. Спробуйте пізніше.|No EXE with a checksum is available yet. Try again later.")}</p>}.into_any()
            }else{
                view!{
                <p>{tr("Виберіть файл для Windows x64. Viter перевірить SHA-256 і збереже його в папці «Завантаження» без автоматичного запуску.|Choose a Windows x64 file. Viter will verify SHA-256 and save it in Downloads without running it.")}</p>
                {info.files.into_iter().enumerate().map(|(i,f)|view!{
                    <div class="line update-file">
                    <div><strong>{tr(if f.installer{"Інсталятор|Installer"}else{"Окремий EXE|Portable EXE"})}</strong>
                    <div class="sub">{a.bytes(Some(f.size))}</div></div>
                    <div class="grow"></div>
                    {f.installer.then(|| action_button(a,&format!("install-update:{i}"),"refresh-cw","Встановити в 1 клік|Install (1-click)"))}
                    {action_button(a,&format!("download-update:{i}"),"download","Завантажити|Download")}
                    </div>
                }).collect_view()}
                }.into_any()
            }}
            {again()}
        }.into_any(),
        Phase::Downloading{version,size,stopping}=>view!{
            <strong>{format!("{} {version}",tr("Завантаження|Downloading"))}</strong>
            {move||{let n=RECEIVED.with(|s|s.get()).min(size);view!{
                <progress max=size value=n></progress><span class="sub">{format!("{}%",n*100/size.max(1))}</span>
            }}}
            <button data-act="cancel-update" disabled=stopping>{tr(if stopping{"Скасовуємо…|Cancelling…"}else{"Скасувати завантаження|Cancel download"})}</button>
        }.into_any(),
        Phase::Saved{path,installer}=>view!{
            <div class="line update-ok">{icon("check")}{tr("Завантажено · SHA-256 збігається|Downloaded · SHA-256 verified")}</div>
            <p class="update-path">{path}</p>
            <p>{tr(if installer{"Закрийте Viter і запустіть інсталятор, щоб оновити застосунок.|Close Viter and run the installer to update."}else{"Це окрема версія. Закрийте Viter і запустіть завантажений EXE.|This is a portable version. Close Viter and launch the downloaded EXE."})}</p>
            <div class="group">{action_button(a,"show-update","folder-open","Показати у папці|Show in folder")}{again()}</div>
        }.into_any(),
        Phase::Error(message)=>view!{
            <p role="alert">{tr(&message)}</p>
            {again()}
        }.into_any(),
    };
    view!{
        <div class="update-panel">
        <div class="line"><b class="brand"></b><strong>{format!("Viter Files  {}",a.version)}</strong><div class="grow"></div><span class="sub">"Windows x64"</span></div>
        <div class="update-result" role="status">{body}</div>
        </div>
    }.into_any()
}
