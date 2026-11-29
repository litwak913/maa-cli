use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Serialize, Clone)]
#[serde(untagged)]
pub enum ExtraConnectionConfig {
    MaaFw(ExtraConnectionConfigMaaFw),
}

impl ExtraConnectionConfig {
    pub fn name(&self) -> &str {
        match self {
            Self::MaaFw(..) => "MaaFw",
        }
    }

    pub fn get_for_waydroid_wlr(
        wlr_socket_path: Option<&Path>,
        screencap_method: MaaFwLinuxScreencapMethod,
    ) -> Result<Self> {
        let socket_path = resolve_wlr_socket_path(
            wlr_socket_path,
            std::env::var_os("XDG_RUNTIME_DIR")
                .as_deref()
                .map(Path::new),
            std::env::var("WAYLAND_DISPLAY").ok().as_deref(),
        )
        .with_context(|| {
            "Failed to resolve the Wayland socket of the nested compositor, \
             please set `wlr_socket_path` in the connection configuration"
        })?;

        Ok(Self::MaaFw(ExtraConnectionConfigMaaFw {
            control_unit: MaaFwControlUnitLibraryName::Linux,
            screencap_method: screencap_method as u32,
            input_method: MaaFwLinuxInputMethod::Wlr as u32,
            wlr_socket_path: Some(socket_path),
            ..Default::default()
        }))
    }

    pub fn get_for_gamescope() -> Result<Self> {
        let pw_out = Command::new("pw-cli")
            .args(["ls", "Node"])
            .output()
            .context("Failed to run 'pw-cli' to get gamescope node id")?;

        if !pw_out.status.success() {
            bail!("'pw-cli ls Node' exited with {}", pw_out.status)
        };

        let Some(pw_node_id) = find_gamescope_id(&String::from_utf8_lossy(&pw_out.stdout)) else {
            bail!("Can't find gamescope pipewire node id")
        };

        let eis_socket_path = "/run/user/1000/gamescope-0-ei".into();

        Ok(Self::MaaFw(ExtraConnectionConfigMaaFw {
            control_unit: MaaFwControlUnitLibraryName::Linux,
            screencap_method: MaaFwLinuxScreencapMethod::PipeWire as u32,
            input_method: MaaFwLinuxInputMethod::Libei as u32,
            pw_node_id: Some(pw_node_id),
            eis_socket_path: Some(eis_socket_path),
            ..Default::default()
        }))
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Serialize, Clone, Default)]
pub struct ExtraConnectionConfigMaaFw {
    // Used by MaaCore's MaaFwController::connect_with_extras
    control_unit: MaaFwControlUnitLibraryName,
    #[serde(skip_serializing_if = "Option::is_none")]
    screen_resolution: Option<ScreenResolution>,

    // Used by MaaFramework's MaaLinuxControllerCreate invoked by MaaCore
    // See https://maafw.com/docs/2.2-IntegratedInterfaceOverview#maalinuxcontrollercreate
    screencap_method: u32,
    input_method: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    wlr_socket_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pw_socket_fd: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pw_node_id: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uinput_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uinput_screen_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uinput_screen_height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    eis_socket_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    use_win32_vk_code: Option<u32>,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone, Default)]
pub enum MaaFwControlUnitLibraryName {
    #[default]
    Adb,
    Linux,
    #[allow(unused)]
    AndroidNative,
}

impl MaaFwControlUnitLibraryName {
    const fn to_str(&self) -> &'static str {
        match self {
            Self::Adb => "MaaAdbControlUnit",
            Self::Linux => "MaaLinuxControlUnit",
            Self::AndroidNative => "MaaAndroidNativeControlUnit",
        }
    }
}

impl serde::Serialize for MaaFwControlUnitLibraryName {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.to_str())
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone, Serialize)]
pub struct ScreenResolution {
    width: u32,
    height: u32,
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone, Copy, Default)]
pub enum MaaFwLinuxScreencapMethod {
    #[default]
    Wlr = 1,
    ExtImage = 2,
    PipeWire = 4,
}

impl<'de> Deserialize<'de> for MaaFwLinuxScreencapMethod {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct ScreencapMethodVisitor;

        impl serde::de::Visitor<'_> for ScreencapMethodVisitor {
            type Value = MaaFwLinuxScreencapMethod;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a MaaFw Linux screencap method name")
            }

            fn visit_str<E>(self, value: &str) -> std::result::Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                match value {
                    "Wlr" | "wlr" => Ok(MaaFwLinuxScreencapMethod::Wlr),
                    "ExtImage" | "ext_image" | "extimage" => {
                        Ok(MaaFwLinuxScreencapMethod::ExtImage)
                    }
                    _ => Err(E::custom(format!(
                        "unknown screencap method `{value}`, expected one of `Wlr`, `ExtImage`"
                    ))),
                }
            }
        }

        deserializer.deserialize_str(ScreencapMethodVisitor)
    }
}

#[cfg_attr(test, derive(Debug, PartialEq))]
#[derive(Clone, Default)]
pub enum MaaFwLinuxInputMethod {
    #[default]
    Wlr = 1,
    #[allow(unused)]
    UInput = 2,
    Libei = 4,
}

fn find_gamescope_id(input: &str) -> Option<u32> {
    let mut current_id: Option<u32> = None;

    for line in input.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("id ") {
            if let Some((id_str, _)) = rest.split_once(',') {
                current_id = id_str.trim().parse::<u32>().ok();
            }
        } else if let Some(rest) = line.strip_prefix("node.name = ") {
            let name = rest.trim().trim_matches('"');
            if name == "gamescope" {
                return current_id;
            }
        }
    }

    None
}

/// Resolve the Wayland socket path of the compositor to control.
///
/// Precedence: the user-configured path, then `$WAYLAND_DISPLAY` (an absolute
/// path is used as-is, a bare socket name is resolved under `$XDG_RUNTIME_DIR`),
/// then `wayland-0` under `$XDG_RUNTIME_DIR`. Returns `None` if nothing can be
/// resolved.
fn resolve_wlr_socket_path(
    configured: Option<&Path>,
    xdg_runtime_dir: Option<&Path>,
    wayland_display: Option<&str>,
) -> Option<PathBuf> {
    if let Some(configured) = configured {
        return Some(configured.to_owned());
    }

    let runtime_dir = xdg_runtime_dir?;

    if let Some(display) = wayland_display {
        let display_path = Path::new(display);
        if display_path.is_absolute() {
            return Some(display_path.to_owned());
        }
        return Some(runtime_dir.join(display_path));
    }

    Some(runtime_dir.join("wayland-0"))
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use serde_test::{Token, assert_de_tokens, assert_de_tokens_error};

    use super::*;

    #[test]
    fn screencap_method_deserialize() {
        assert_de_tokens(&MaaFwLinuxScreencapMethod::Wlr, &[Token::Str("Wlr")]);
        assert_de_tokens(&MaaFwLinuxScreencapMethod::Wlr, &[Token::Str("wlr")]);
        assert_de_tokens(&MaaFwLinuxScreencapMethod::ExtImage, &[Token::Str(
            "ExtImage",
        )]);
        assert_de_tokens(&MaaFwLinuxScreencapMethod::ExtImage, &[Token::Str(
            "ext_image",
        )]);

        assert_de_tokens_error::<MaaFwLinuxScreencapMethod>(
            &[Token::Str("PipeWire")],
            "unknown screencap method `PipeWire`, expected one of `Wlr`, `ExtImage`",
        );
    }

    #[test]
    fn resolves_wlr_socket_path_by_precedence() {
        // The configured path wins over everything else.
        assert_eq!(
            resolve_wlr_socket_path(
                Some(Path::new("/run/user/1000/wayland-1")),
                Some(Path::new("/run/user/1000")),
                Some("wayland-0"),
            ),
            Some(PathBuf::from("/run/user/1000/wayland-1"))
        );

        // An absolute $WAYLAND_DISPLAY is used as-is.
        assert_eq!(
            resolve_wlr_socket_path(
                None,
                Some(Path::new("/run/user/1000")),
                Some("/tmp/opencode/wayland-9"),
            ),
            Some(PathBuf::from("/tmp/opencode/wayland-9"))
        );

        // A bare $WAYLAND_DISPLAY is resolved under $XDG_RUNTIME_DIR.
        assert_eq!(
            resolve_wlr_socket_path(None, Some(Path::new("/run/user/1000")), Some("wayland-1"),),
            Some(PathBuf::from("/run/user/1000/wayland-1"))
        );

        // Fall back to wayland-0 under $XDG_RUNTIME_DIR.
        assert_eq!(
            resolve_wlr_socket_path(None, Some(Path::new("/run/user/1000")), None),
            Some(PathBuf::from("/run/user/1000/wayland-0"))
        );

        // Without $XDG_RUNTIME_DIR nothing can be resolved.
        assert_eq!(resolve_wlr_socket_path(None, None, Some("wayland-1")), None);
        assert_eq!(resolve_wlr_socket_path(None, None, None), None);
    }

    #[test]
    fn waydroid_wlr_extras_json() {
        let config = ExtraConnectionConfig::get_for_waydroid_wlr(
            Some(Path::new("/run/user/1000/wayland-1")),
            MaaFwLinuxScreencapMethod::default(),
        )
        .unwrap();
        let ExtraConnectionConfig::MaaFw(extras) = &config;
        assert_eq!(
            serde_json::to_value(extras).unwrap(),
            serde_json::json!({
                "control_unit": "MaaLinuxControlUnit",
                "screencap_method": 1,
                "input_method": 1,
                "wlr_socket_path": "/run/user/1000/wayland-1",
            })
        );

        let config = ExtraConnectionConfig::get_for_waydroid_wlr(
            Some(Path::new("/run/user/1000/wayland-1")),
            MaaFwLinuxScreencapMethod::ExtImage,
        )
        .unwrap();
        let ExtraConnectionConfig::MaaFw(extras) = &config;
        assert_eq!(
            serde_json::to_value(extras).unwrap(),
            serde_json::json!({
                "control_unit": "MaaLinuxControlUnit",
                "screencap_method": 2,
                "input_method": 1,
                "wlr_socket_path": "/run/user/1000/wayland-1",
            })
        );

        assert_eq!(config.name(), "MaaFw");
    }

    #[test]
    fn gamescope_extras_json() {
        let extras = ExtraConnectionConfigMaaFw {
            control_unit: MaaFwControlUnitLibraryName::Linux,
            screencap_method: MaaFwLinuxScreencapMethod::PipeWire as u32,
            input_method: MaaFwLinuxInputMethod::Libei as u32,
            pw_node_id: Some(70),
            eis_socket_path: Some("/run/user/1000/gamescope-0-ei".into()),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(&extras).unwrap(),
            serde_json::json!({
                "control_unit": "MaaLinuxControlUnit",
                "screencap_method": 4,
                "input_method": 4,
                "pw_node_id": 70,
                "eis_socket_path": "/run/user/1000/gamescope-0-ei",
            })
        );
    }

    #[test]
    fn find_gamescope_id_parses_pw_cli_output() {
        let pw_output = "\
id 42, type PipeWire:Interface:Node
\tnode.name = \"some-other-node\"
id 70, type PipeWire:Interface:Node
\tnode.name = \"gamescope\"
id 71, type PipeWire:Interface:Node
\tnode.name = \"gamescope-reshade\"\
";
        assert_eq!(super::find_gamescope_id(pw_output), Some(70));

        assert_eq!(
            find_gamescope_id("id 42, type PipeWire:Interface:Node\n\tnode.name = \"foo\""),
            None
        );
    }
}
