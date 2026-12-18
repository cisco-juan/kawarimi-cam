//! UI strings and locale-aware labels. The selected `Language` picks a static `Strings`
//! table, and core-provided English labels (`SubstitutionKind`, `Sensitivity`) are mapped
//! here so `kawarimi-core` stays language-neutral.

use kawarimi_core::engine::Sensitivity;
use kawarimi_core::sprites::SubstitutionKind;

use crate::settings::Language;

macro_rules! define_strings {
    ($($field:ident),+ $(,)?) => {
        pub struct Strings {
            $(pub $field: &'static str,)+
        }

        impl Strings {
            #[cfg(test)]
            fn entries(&self) -> Vec<(&'static str, &'static str)> {
                vec![$( (stringify!($field), self.$field), )+]
            }
        }
    };
}

define_strings!(
    // Brand
    brand_subtitle,
    // Stage
    live_cam,
    demo_feed_upper,
    hand_singular,
    hand_plural,
    hand_seal_overline,
    hand_seal_hint,
    clone_seal_overline,
    clone_seal_hint,
    seal_hold,
    seal_locked,
    clone_meter_overline,
    clone_seal_hold,
    clone_seal_locked,
    clone_banner_subtitle,
    countdown_overline,
    countdown_directions,
    countdown_note,
    // Camera / model error cards
    camera_error_overline,
    camera_error_title,
    camera_error_hint,
    retry_camera,
    model_error_overline,
    model_error_title,
    // Metrics bar
    metric_hands,
    metric_tracked_singular,
    metric_tracked_plural,
    metric_seal_score,
    metric_pipeline,
    metric_source,
    demo_feed_lower,
    source_demo,
    // Sidebar / effect card
    settings_entry,
    open_settings_a11y,
    effect_overline,
    status_armed,
    status_sealing,
    status_casting,
    effect_title,
    step_seal,
    step_hold,
    step_poof,
    clone_effect_title,
    clone_effect_desc,
    clone_status_active,
    clone_status_armed,
    // Background plate card
    plate_overline,
    plate_state_capturing,
    plate_state_locked_clean,
    plate_state_locked_partial,
    plate_state_waiting,
    plate_none,
    plate_recapturing_title,
    plate_recapturing_desc,
    plate_clean_title,
    plate_partial_title,
    plate_demo_title,
    plate_demo_desc,
    plate_waiting_title,
    recapture_btn,
    capture_btn,
    // Controls card
    controls_overline,
    skeleton_title,
    skeleton_sub,
    skeleton_toggle_a11y,
    mirror_title,
    mirror_sub,
    mirror_toggle_a11y,
    sensitivity_title,
    sensitivity_sub,
    trigger_a11y,
    trigger_btn,
    trigger_clones_btn,
    trigger_clones_a11y,
    // Footer
    scene_live,
    scene_seal,
    scene_kawarimi,
    scene_setup,
    scene_clones,
    // Settings modal
    prefs_overline,
    settings_title,
    close_settings_a11y,
    close_btn,
    substitution_object_overline,
    custom_image_current,
    custom_image_none,
    custom_upload_btn,
    custom_upload_a11y,
    custom_remove_btn,
    custom_remove_a11y,
    custom_dialog_title,
    custom_dialog_filter,
    language_title,
    language_sub,
    camera_gesture_overline,
    // Virtual camera
    virtual_camera_overline,
    virtual_camera_title,
    virtual_camera_sub,
    virtual_camera_toggle_a11y,
    virtual_camera_chip,
    vcam_meeting_hint,
    vcam_skeleton_note,
    vcam_no_device_title,
    vcam_no_device_instruction,
    vcam_load_btn,
    vcam_loading,
    vcam_load_ok,
    vcam_error_title,
    vcam_retry_note,
    vcam_starting,
    autosave_note,
);

pub const ES: Strings = Strings {
    brand_subtitle: "EFECTOS DE CÁMARA JUTSU",
    live_cam: "CÁMARA EN VIVO",
    demo_feed_upper: "VIDEO DEMO",
    hand_singular: "MANO",
    hand_plural: "MANOS",
    hand_seal_overline: "Sello de mano · kawarimi",
    hand_seal_hint: "Con una sola mano: junta índice y medio, flexiona anular y meñique · mantén 0.35s",
    clone_seal_overline: "Sello de clones · kage bunshin",
    clone_seal_hint: "Con ambas manos: cruza los dedos índice y medio en + · mantén 0.4 s",
    seal_hold: "SELLO RECONOCIDO — MANTÉN",
    seal_locked: "SELLO FIJADO — EJECUTANDO",
    clone_meter_overline: "Sello de clones",
    clone_seal_hold: "SELLO DE CLONES RECONOCIDO — MANTÉN",
    clone_seal_locked: "CLONES LISTOS — INVOCANDO",
    clone_banner_subtitle: "JUTSU DE CLONES DE SOMBRA · MULTIPLICACIÓN",
    countdown_overline: "Recapturando fondo",
    countdown_directions: "Sal del encuadre — permanece inmóvil",
    countdown_note: "El primer fotograma vacío se fija como la nueva placa limpia",
    camera_error_overline: "Cámara no disponible",
    camera_error_title: "No se pudo iniciar la cámara web",
    camera_error_hint: "Revisa el cable y los permisos de la cámara y vuelve a intentarlo, o inicia con --demo para usar el video de demostración animado.",
    retry_camera: "Reintentar cámara",
    model_error_overline: "Error del modelo",
    model_error_title: "Los modelos en el dispositivo no se cargaron",
    metric_hands: "Manos",
    metric_tracked_singular: "detectada",
    metric_tracked_plural: "detectadas",
    metric_seal_score: "Puntuación del sello",
    metric_pipeline: "Proceso",
    metric_source: "Fuente",
    demo_feed_lower: "video demo",
    source_demo: "Video demo",
    settings_entry: "Ajustes",
    open_settings_a11y: "Abrir ajustes",
    effect_overline: "Efecto activo",
    status_armed: "LISTO",
    status_sealing: "SELLANDO",
    status_casting: "EJECUTANDO",
    effect_title: "Jutsu de sustitución",
    step_seal: "SELLO",
    step_hold: "MANTÉN 0.35s",
    step_poof: "PUF",
    clone_effect_title: "Clones de sombra",
    clone_effect_desc: "Cruza los dedos índice y medio de ambas manos y mantén. Copias tuyas aparecen entre humo hasta llenar la pantalla y todo estalla en una nube.",
    clone_status_active: "CLONANDO",
    clone_status_armed: "ARMADO",
    plate_overline: "Placa de fondo",
    plate_state_capturing: "CAPTURANDO",
    plate_state_locked_clean: "BLOQUEADA · LIMPIA",
    plate_state_locked_partial: "BLOQUEADA · PARCIAL",
    plate_state_waiting: "EN ESPERA",
    plate_none: "SIN PLACA",
    plate_recapturing_title: "Recapturando la habitación",
    plate_recapturing_desc: "Sal del encuadre. El primer fotograma vacío se convierte en la placa limpia.",
    plate_clean_title: "Placa limpia lista",
    plate_partial_title: "Placa parcial bloqueada",
    plate_demo_title: "Placa demo lista",
    plate_demo_desc: "El video de demostración animado usa la habitación ilustrada como placa limpia.",
    plate_waiting_title: "Esperando un fotograma limpio",
    recapture_btn: "Recapturar fondo",
    capture_btn: "Capturar fondo",
    controls_overline: "Controles",
    skeleton_title: "Esqueleto de la mano",
    skeleton_sub: "21 puntos + anillo de sello",
    skeleton_toggle_a11y: "Mostrar esqueleto de la mano",
    mirror_title: "Espejar cámara",
    mirror_sub: "Vista espejada de la imagen",
    mirror_toggle_a11y: "Espejar cámara",
    sensitivity_title: "Sensibilidad del sello",
    sensitivity_sub: "Estrictez del filtro de gestos",
    trigger_a11y: "Activar efecto",
    trigger_btn: "Activar efecto",
    trigger_clones_btn: "Invocar clones de sombra",
    trigger_clones_a11y: "Invocar clones de sombra ahora",
    scene_live: "escena: live",
    scene_seal: "escena: seal",
    scene_kawarimi: "escena: kawarimi",
    scene_setup: "escena: setup",
    scene_clones: "escena: clones",
    prefs_overline: "Preferencias",
    settings_title: "Ajustes",
    close_settings_a11y: "Cerrar ajustes",
    close_btn: "Cerrar",
    substitution_object_overline: "Objeto de sustitución",
    custom_image_current: "Archivo actual",
    custom_image_none: "Sin imagen cargada",
    custom_upload_btn: "Elegir imagen…",
    custom_upload_a11y: "Elegir imagen personalizada",
    custom_remove_btn: "Quitar imagen",
    custom_remove_a11y: "Quitar imagen personalizada",
    custom_dialog_title: "Elegir imagen personalizada",
    custom_dialog_filter: "Imágenes (PNG, JPG)",
    language_title: "Idioma",
    language_sub: "Idioma de la interfaz",
    camera_gesture_overline: "Cámara y gesto",
    virtual_camera_overline: "Cámara virtual",
    virtual_camera_title: "Cámara virtual para reuniones",
    virtual_camera_sub: "Expone el video procesado como cámara web para Zoom, Meet o Discord.",
    virtual_camera_toggle_a11y: "Activar cámara virtual",
    virtual_camera_chip: "CÁMARA VIRTUAL",
    vcam_meeting_hint: "En tu reunión elegí «Kawarimi Cam» como cámara. Podés minimizar esta ventana.",
    vcam_skeleton_note: "Lo que se transmite es lo que muestra la vista previa; si el esqueleto de la mano está activado, también se incluye. Desactivalo arriba si no lo querés.",
    vcam_no_device_title: "No se encontró el dispositivo v4l2loopback.",
    vcam_no_device_instruction: "Cargá el módulo una vez (te va a pedir tu contraseña):",
    vcam_load_btn: "Cargar módulo v4l2loopback",
    vcam_loading: "Pidiendo permisos…",
    vcam_load_ok: "Módulo cargado. Conectando…",
    vcam_error_title: "Error de la cámara virtual",
    vcam_retry_note: "Se reintenta automáticamente.",
    vcam_starting: "Iniciando cámara virtual…",
    autosave_note: "Los cambios se guardan automáticamente",
};

pub const EN: Strings = Strings {
    brand_subtitle: "JUTSU CAMERA EFFECTS",
    live_cam: "LIVE CAM",
    demo_feed_upper: "DEMO FEED",
    hand_singular: "HAND",
    hand_plural: "HANDS",
    hand_seal_overline: "Hand seal · kawarimi",
    hand_seal_hint: "With one hand: press index + middle together, curl ring + pinky · hold 0.35s",
    clone_seal_overline: "Clone seal · shadow clones",
    clone_seal_hint: "With both hands: cross index + middle fingers into a + · hold 0.4s",
    seal_hold: "SEAL RECOGNIZED — HOLD",
    seal_locked: "SEAL LOCKED — CASTING",
    clone_meter_overline: "Clone seal",
    clone_seal_hold: "CLONE SEAL RECOGNIZED — HOLD",
    clone_seal_locked: "CLONES READY — CASTING",
    clone_banner_subtitle: "SHADOW CLONE JUTSU · MULTIPLYING",
    countdown_overline: "Recapturing background",
    countdown_directions: "Step out of frame — hold still",
    countdown_note: "The first empty frame locks as the new clean plate",
    camera_error_overline: "Camera unavailable",
    camera_error_title: "Could not start the webcam",
    camera_error_hint: "Check the camera cable / permissions, then retry — or launch with --demo for the animated demo feed.",
    retry_camera: "Retry camera",
    model_error_overline: "Model error",
    model_error_title: "On-device models did not load",
    metric_hands: "Hands",
    metric_tracked_singular: "tracked",
    metric_tracked_plural: "tracked",
    metric_seal_score: "Seal score",
    metric_pipeline: "Pipeline",
    metric_source: "Source",
    demo_feed_lower: "demo feed",
    source_demo: "Demo feed",
    settings_entry: "Settings",
    open_settings_a11y: "Open settings",
    effect_overline: "Active effect",
    status_armed: "ARMED",
    status_sealing: "SEALING",
    status_casting: "CASTING",
    effect_title: "Substitution Jutsu",
    step_seal: "SEAL",
    step_hold: "HOLD 0.35s",
    step_poof: "POOF",
    clone_effect_title: "Shadow clones",
    clone_effect_desc: "Cross the index and middle fingers of both hands and hold. Copies of you pop in through smoke, fill the screen and burst into a cloud.",
    clone_status_active: "CLONING",
    clone_status_armed: "ARMED",
    plate_overline: "Background plate",
    plate_state_capturing: "CAPTURING",
    plate_state_locked_clean: "LOCKED · CLEAN",
    plate_state_locked_partial: "LOCKED · PARTIAL",
    plate_state_waiting: "WAITING",
    plate_none: "NO PLATE",
    plate_recapturing_title: "Recapturing the room",
    plate_recapturing_desc: "Step out of frame. The first empty frame becomes the clean plate.",
    plate_clean_title: "Clean plate ready",
    plate_partial_title: "Partial plate locked",
    plate_demo_title: "Demo plate ready",
    plate_demo_desc: "The animated demo feed uses the illustrated room as its clean plate.",
    plate_waiting_title: "Waiting for a clean frame",
    recapture_btn: "Recapture background",
    capture_btn: "Capture background",
    controls_overline: "Controls",
    skeleton_title: "Hand skeleton",
    skeleton_sub: "21 landmarks + seal ring",
    skeleton_toggle_a11y: "Show hand skeleton",
    mirror_title: "Mirror camera",
    mirror_sub: "Selfie view of the feed",
    mirror_toggle_a11y: "Mirror camera",
    sensitivity_title: "Seal sensitivity",
    sensitivity_sub: "How strict the gesture gate is",
    trigger_a11y: "Trigger effect",
    trigger_btn: "Trigger effect",
    trigger_clones_btn: "Summon shadow clones",
    trigger_clones_a11y: "Summon shadow clones now",
    scene_live: "scene: live",
    scene_seal: "scene: seal",
    scene_kawarimi: "scene: kawarimi",
    scene_setup: "scene: setup",
    scene_clones: "scene: clones",
    prefs_overline: "Preferences",
    settings_title: "Settings",
    close_settings_a11y: "Close settings",
    close_btn: "Close",
    substitution_object_overline: "Substitution object",
    custom_image_current: "Current file",
    custom_image_none: "No image loaded",
    custom_upload_btn: "Choose image…",
    custom_upload_a11y: "Choose custom image",
    custom_remove_btn: "Remove image",
    custom_remove_a11y: "Remove custom image",
    custom_dialog_title: "Choose custom image",
    custom_dialog_filter: "Images (PNG, JPG)",
    language_title: "Language",
    language_sub: "Interface language preference",
    camera_gesture_overline: "Camera & gesture",
    virtual_camera_overline: "Virtual camera",
    virtual_camera_title: "Virtual camera for meetings",
    virtual_camera_sub: "Exposes the processed video as a webcam for Zoom, Meet or Discord.",
    virtual_camera_toggle_a11y: "Enable virtual camera",
    virtual_camera_chip: "VIRTUAL CAM",
    vcam_meeting_hint: "In your meeting choose “Kawarimi Cam” as the camera. You can minimize this window.",
    vcam_skeleton_note: "The transmitted video is what the preview shows; if the hand skeleton is enabled, it is included. Turn it off above if you don't want it.",
    vcam_no_device_title: "The v4l2loopback device was not found.",
    vcam_no_device_instruction: "Load the module once (you will be asked for your password):",
    vcam_load_btn: "Load v4l2loopback module",
    vcam_loading: "Requesting permissions…",
    vcam_load_ok: "Module loaded. Connecting…",
    vcam_error_title: "Virtual camera error",
    vcam_retry_note: "Retrying automatically.",
    vcam_starting: "Starting virtual camera…",
    autosave_note: "Changes are saved automatically",
};

pub fn strings(lang: Language) -> &'static Strings {
    match lang {
        Language::Es => &ES,
        Language::En => &EN,
    }
}

fn kind_label_es(kind: SubstitutionKind) -> &'static str {
    match kind {
        SubstitutionKind::Log => "Tronco",
        SubstitutionKind::Barrel => "Barril",
        SubstitutionKind::Crate => "Caja",
        SubstitutionKind::Rock => "Roca",
        SubstitutionKind::TrainingDummy => "Muñeco de entrenamiento",
        SubstitutionKind::Custom => "Imagen personalizada",
    }
}

fn kind_description_es(kind: SubstitutionKind) -> &'static str {
    match kind {
        SubstitutionKind::Log => "El tronco de sustitución clásico con un brote de hojas.",
        SubstitutionKind::Barrel => "Un barril de madera con franjas y aros de hierro.",
        SubstitutionKind::Crate => "Una caja de madera robusta con tablones y un refuerzo en X.",
        SubstitutionKind::Rock => "Una roca con musgo en estilo anime.",
        SubstitutionKind::TrainingDummy => "Un muñeco de entrenamiento relleno de paja con una diana pintada.",
        SubstitutionKind::Custom => "Tu propia imagen, ajustada a la sustitución.",
    }
}

fn sensitivity_label_es(sensitivity: Sensitivity) -> &'static str {
    match sensitivity {
        Sensitivity::Easy => "Fácil",
        Sensitivity::Normal => "Normal",
        Sensitivity::Strict => "Estricta",
    }
}

pub fn kind_label(lang: Language, kind: SubstitutionKind) -> &'static str {
    match lang {
        Language::Es => kind_label_es(kind),
        Language::En => kind.label(),
    }
}

pub fn kind_description(lang: Language, kind: SubstitutionKind) -> &'static str {
    match lang {
        Language::Es => kind_description_es(kind),
        Language::En => kind.description(),
    }
}

pub fn sensitivity_label(lang: Language, sensitivity: Sensitivity) -> &'static str {
    match lang {
        Language::Es => sensitivity_label_es(sensitivity),
        Language::En => sensitivity.label(),
    }
}

/// Display name for the HUD source field (`Camera <n>` / `Demo feed` from the worker).
pub fn source_label(lang: Language, raw: &str) -> String {
    let table = strings(lang);
    if raw == "Demo feed" {
        return table.source_demo.to_string();
    }
    if let Some(index) = raw.strip_prefix("Camera ") {
        return match lang {
            Language::Es => format!("Cámara {index}"),
            Language::En => format!("Camera {index}"),
        };
    }
    raw.to_string()
}

pub fn banner_subtitle(lang: Language, kind: SubstitutionKind) -> String {
    let label = kind_label(lang, kind).to_uppercase();
    match lang {
        Language::Es => format!("JUTSU DE SUSTITUCIÓN · OBJETIVO REEMPLAZADO POR {label}"),
        Language::En => format!("SUBSTITUTION JUTSU · TARGET REPLACED WITH {label}"),
    }
}

pub fn effect_desc(lang: Language, kind: SubstitutionKind) -> String {
    let label = kind_label(lang, kind).to_lowercase();
    match lang {
        Language::Es => format!(
            "Haz un sello con dos dedos y mantenlo. ¡Puf! Desapareces y tu {label} ocupa tu lugar, dejando solo la habitación detrás."
        ),
        Language::En => format!(
            "Seal with two fingers and hold. Poof — you vanish and your {label} takes your place, leaving only the room behind."
        ),
    }
}

pub fn plate_clean_desc(lang: Language, kind: SubstitutionKind) -> String {
    let label = kind_label(lang, kind).to_lowercase();
    match lang {
        Language::Es => format!("La habitación sin ti. Se revela detrás de tu {label} cuando se activa el jutsu."),
        Language::En => format!("The room without you. Revealed behind the {label} when the jutsu fires."),
    }
}

pub fn plate_partial_desc(lang: Language, coverage_percent: f32) -> String {
    match lang {
        Language::Es => format!(
            "Se observó el {coverage_percent:.0}% de la habitación; el resto se reconstruyó a partir de los colores de la pared. Presiona R y sal del encuadre para obtener una placa perfecta píxel a píxel."
        ),
        Language::En => format!(
            "{coverage_percent:.0}% of the room observed; the rest was reconstructed from the wall colours. Press R and step out for a pixel-perfect plate."
        ),
    }
}

pub fn plate_waiting_desc(lang: Language, coverage_percent: f32) -> String {
    match lang {
        Language::Es => format!(
            "{coverage_percent:.0}% recopilado. Presiona R y sal del encuadre para que la habitación se capture sin ti."
        ),
        Language::En => format!(
            "{coverage_percent:.0}% collected. Press R and step out of frame so the room is captured without you."
        ),
    }
}

pub fn pipeline_stats(lang: Language, hands_ms: f32, seg_ms: f32) -> String {
    match lang {
        Language::Es => format!("manos {hands_ms:.1} ms · máscara {seg_ms:.0} ms"),
        Language::En => format!("hands {hands_ms:.1} ms · matte {seg_ms:.0} ms"),
    }
}

pub fn source_sub(lang: Language, camera_label: &str) -> String {
    match lang {
        Language::Es => format!("{camera_label} · local"),
        Language::En => format!("{camera_label} · on-device"),
    }
}

pub fn saved_to(lang: Language, path: impl std::fmt::Display) -> String {
    match lang {
        Language::Es => format!("Guardado en {path}"),
        Language::En => format!("Saved to {path}"),
    }
}

pub fn save_failed(lang: Language, path: impl std::fmt::Display, error: impl std::fmt::Display) -> String {
    match lang {
        Language::Es => format!("no se pudo guardar la configuración en {path}: {error}"),
        Language::En => format!("could not save settings to {path}: {error}"),
    }
}

pub fn custom_image_load_failed(lang: Language, detail: impl std::fmt::Display) -> String {
    match lang {
        Language::Es => format!("No se pudo cargar la imagen: {detail}"),
        Language::En => format!("Could not load the image: {detail}"),
    }
}

pub fn custom_image_dialog_failed(lang: Language, detail: impl std::fmt::Display) -> String {
    match lang {
        Language::Es => format!("No se pudo abrir el selector de archivos: {detail}"),
        Language::En => format!("Could not open the file picker: {detail}"),
    }
}

pub fn vcam_streaming(lang: Language, device: &str) -> String {
    match lang {
        Language::Es => format!("Transmitiendo en {device}"),
        Language::En => format!("Streaming on {device}"),
    }
}

pub fn vcam_load_failed(lang: Language, detail: impl std::fmt::Display) -> String {
    match lang {
        Language::Es => format!("No se pudo cargar el módulo: {detail}"),
        Language::En => format!("Could not load the module: {detail}"),
    }
}

/// Shell command shown to the user for the manual one-time module load (`sudo …`).
pub fn vcam_load_command() -> String {
    format!("sudo {}", kawarimi_core::vcam::modprobe_shell_command())
}

/// Hint pointing at the persistent modprobe.d file (the path comes from core).
pub fn vcam_permanent_hint(lang: Language) -> String {
    let path = kawarimi_core::vcam::permanent_config_path();
    match lang {
        Language::Es => format!("Para conservarlo después de reiniciar, agregá esta línea a {path}:"),
        Language::En => format!("To keep it after reboot, add this line to {path}:"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_non_empty_and_distinct_strings() {
        for (name, table) in [("es", &ES), ("en", &EN)] {
            for (field, value) in table.entries() {
                assert!(!value.trim().is_empty(), "{name}.{field} must not be empty");
            }
        }
        let es = ES.entries();
        let en = EN.entries();
        assert_eq!(es.len(), en.len());
        for ((field_es, value_es), (field_en, value_en)) in es.into_iter().zip(en) {
            assert_eq!(field_es, field_en);
            assert_ne!(value_es, value_en, "{field_es} must differ between Spanish and English");
            assert_eq!(
                value_es.matches('{').count(),
                value_en.matches('{').count(),
                "{field_es}: format placeholder count differs"
            );
            assert_eq!(
                value_es.matches('}').count(),
                value_en.matches('}').count(),
                "{field_es}: format placeholder count differs"
            );
        }
    }

    #[test]
    fn kind_labels_and_descriptions_cover_all_variants() {
        for kind in SubstitutionKind::ALL {
            let es_label = kind_label(Language::Es, kind);
            let es_desc = kind_description(Language::Es, kind);
            assert!(!es_label.trim().is_empty(), "{kind:?} Spanish label");
            assert!(!es_desc.trim().is_empty(), "{kind:?} Spanish description");
            assert_eq!(kind_label(Language::En, kind), kind.label());
            assert_eq!(kind_description(Language::En, kind), kind.description());
            assert_ne!(es_label, kind.label(), "{kind:?} should be translated");
            assert_ne!(es_desc, kind.description(), "{kind:?} description should be translated");
        }
        assert_eq!(kind_label(Language::Es, SubstitutionKind::Log), "Tronco");
        assert_eq!(kind_label(Language::Es, SubstitutionKind::Barrel), "Barril");
        assert_eq!(kind_label(Language::Es, SubstitutionKind::Crate), "Caja");
        assert_eq!(kind_label(Language::Es, SubstitutionKind::Rock), "Roca");
        assert_eq!(kind_label(Language::Es, SubstitutionKind::TrainingDummy), "Muñeco de entrenamiento");
        assert_eq!(kind_label(Language::Es, SubstitutionKind::Custom), "Imagen personalizada");
        assert_eq!(kind_label(Language::En, SubstitutionKind::Custom), "Custom image");
        assert_eq!(kind_description(Language::Es, SubstitutionKind::Custom), "Tu propia imagen, ajustada a la sustitución.");
        assert_eq!(SubstitutionKind::ALL.len(), 6);
    }

    #[test]
    fn sensitivity_labels_cover_all_variants() {
        for sensitivity in [Sensitivity::Easy, Sensitivity::Normal, Sensitivity::Strict] {
            let es = sensitivity_label(Language::Es, sensitivity);
            assert!(!es.trim().is_empty(), "{sensitivity:?} Spanish label");
            assert_eq!(sensitivity_label(Language::En, sensitivity), sensitivity.label());
        }
        assert_eq!(sensitivity_label(Language::Es, Sensitivity::Easy), "Fácil");
        assert_eq!(sensitivity_label(Language::Es, Sensitivity::Normal), "Normal");
        assert_eq!(sensitivity_label(Language::Es, Sensitivity::Strict), "Estricta");
    }

    #[test]
    fn source_labels_translate_worker_identifiers() {
        assert_eq!(source_label(Language::Es, "Camera 0"), "Cámara 0");
        assert_eq!(source_label(Language::Es, "Demo feed"), "Video demo");
        assert_eq!(source_label(Language::En, "Camera 0"), "Camera 0");
        assert_eq!(source_label(Language::En, "Demo feed"), "Demo feed");
        assert_eq!(source_label(Language::Es, "Otra fuente"), "Otra fuente");
        assert_eq!(source_label(Language::En, "Otra fuente"), "Otra fuente");
    }

    #[test]
    fn dynamic_strings_are_translated_and_interpolate() {
        for lang in Language::ALL {
            let kind = SubstitutionKind::Barrel;
            for text in [
                banner_subtitle(lang, kind),
                effect_desc(lang, kind),
                plate_clean_desc(lang, kind),
                plate_partial_desc(lang, 42.0),
                plate_waiting_desc(lang, 17.0),
                pipeline_stats(lang, 8.5, 120.0),
                source_sub(lang, "640×480"),
                saved_to(lang, "/tmp/settings.json"),
                save_failed(lang, "/tmp/settings.json", "denied"),
                custom_image_load_failed(lang, "bad image"),
                custom_image_dialog_failed(lang, "denied"),
                vcam_streaming(lang, "/dev/video10"),
                vcam_load_failed(lang, "denied"),
                vcam_permanent_hint(lang),
                vcam_load_command(),
            ] {
                assert!(!text.trim().is_empty(), "{lang:?} produced an empty string");
            }
        }
        let es_banner = banner_subtitle(Language::Es, SubstitutionKind::Barrel);
        let en_banner = banner_subtitle(Language::En, SubstitutionKind::Barrel);
        assert_ne!(es_banner, en_banner);
        assert!(es_banner.contains("BARRIL"), "{es_banner}");
        assert!(en_banner.contains("BARREL"), "{en_banner}");

        let es_effect = effect_desc(Language::Es, SubstitutionKind::TrainingDummy);
        assert!(es_effect.contains("muñeco de entrenamiento"), "{es_effect}");
        assert_ne!(es_effect, effect_desc(Language::En, SubstitutionKind::TrainingDummy));

        assert!(plate_clean_desc(Language::Es, SubstitutionKind::Log).contains("tronco"));
        assert_ne!(plate_clean_desc(Language::Es, SubstitutionKind::Log), plate_clean_desc(Language::En, SubstitutionKind::Log));

        let es_partial = plate_partial_desc(Language::Es, 42.0);
        assert!(es_partial.contains("42%"), "{es_partial}");
        assert_ne!(es_partial, plate_partial_desc(Language::En, 42.0));

        let es_waiting = plate_waiting_desc(Language::Es, 17.0);
        assert!(es_waiting.contains("17%"), "{es_waiting}");
        assert_ne!(es_waiting, plate_waiting_desc(Language::En, 17.0));

        let es_stats = pipeline_stats(Language::Es, 8.5, 120.0);
        assert!(es_stats.contains("8.5 ms") && es_stats.contains("120 ms"), "{es_stats}");
        assert_ne!(es_stats, pipeline_stats(Language::En, 8.5, 120.0));

        let es_source = source_sub(Language::Es, "640×480");
        assert!(es_source.contains("640×480"), "{es_source}");
        assert_ne!(es_source, source_sub(Language::En, "640×480"));

        assert_eq!(saved_to(Language::Es, "/tmp/a.json"), "Guardado en /tmp/a.json");
        assert_eq!(saved_to(Language::En, "/tmp/a.json"), "Saved to /tmp/a.json");
        assert!(save_failed(Language::Es, "/tmp/a.json", "denied").contains("denied"));
        assert_ne!(save_failed(Language::Es, "/tmp/a.json", "denied"), save_failed(Language::En, "/tmp/a.json", "denied"));

        let es_load = custom_image_load_failed(Language::Es, "not an image");
        assert!(es_load.contains("not an image"), "{es_load}");
        assert_ne!(es_load, custom_image_load_failed(Language::En, "not an image"));
        let es_dialog = custom_image_dialog_failed(Language::Es, "busy");
        assert!(es_dialog.contains("busy"), "{es_dialog}");
        assert_ne!(es_dialog, custom_image_dialog_failed(Language::En, "busy"));

        let es_streaming = vcam_streaming(Language::Es, "/dev/video10");
        assert!(es_streaming.contains("/dev/video10"), "{es_streaming}");
        assert!(es_streaming.starts_with("Transmitiendo en "), "{es_streaming}");
        assert_ne!(es_streaming, vcam_streaming(Language::En, "/dev/video10"));

        let es_load_failed = vcam_load_failed(Language::Es, "permission denied");
        assert!(es_load_failed.contains("permission denied"), "{es_load_failed}");
        assert!(es_load_failed.starts_with("No se pudo cargar el módulo: "), "{es_load_failed}");
        assert_ne!(es_load_failed, vcam_load_failed(Language::En, "permission denied"));

        for lang in Language::ALL {
            let hint = vcam_permanent_hint(lang);
            assert!(hint.contains("/etc/modprobe.d/kawarimi-vcam.conf"), "{hint}");
        }
        let cmd = vcam_load_command();
        assert!(cmd.starts_with("sudo modprobe v4l2loopback "), "{cmd}");
        assert!(cmd.contains("video_nr=10"), "{cmd}");
        assert!(cmd.contains("card_label=\"Kawarimi Cam\""), "{cmd}");
        assert!(cmd.contains("exclusive_caps=1"), "{cmd}");
        assert_eq!(ES.virtual_camera_chip, "CÁMARA VIRTUAL");
        assert_eq!(EN.virtual_camera_chip, "VIRTUAL CAM");
    }
}
