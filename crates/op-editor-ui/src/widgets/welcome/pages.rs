use super::*;
use BuiltinAgentPresetKey as Preset;

const TITLES: [&str; 7] = [
    "Welcome",
    "Connect your account",
    "Connect via MCP",
    "Feel right at home.",
    "Import your existing project",
    "Code → Canvas → Code",
    "Stay connected",
];
const SUBTITLES: [&str; 7] = [
    "",
    "Your existing subscriptions and API keys work here.",
    "Use OpenPencil from your favorite coding tools. Choose",
    "The design features you expect.",
    "Bring a website or Figma design onto your canvas.",
    "Connect your local project, or export your design as ready-to-use HTML.",
    "Follow along, get support, or get in touch.",
];
const PRESETS: [(Preset, &str); 6] = [
    (Preset::OpenRouter, "OpenRouter"),
    (Preset::Gemini, "Gemini"),
    (Preset::DeepSeek, "DeepSeek"),
    (Preset::Kimi, "Kimi"),
    (Preset::Zhipu, "GLM"),
    (Preset::Custom, "Custom API"),
];
const CLIENTS: [McpCli; 7] = [
    McpCli::ClaudeCode,
    McpCli::Codex,
    McpCli::GeminiCli,
    McpCli::Antigravity,
    McpCli::OpenCode,
    McpCli::Kiro,
    McpCli::ClaudeDesktop,
];
const SOCIAL: [&str; 3] = ["GitHub", "Get support", "Documentation"];
pub fn community_url(index: usize) -> Option<&'static str> {
    [
        "https://github.com/ZSeven-W/openpencil",
        "https://github.com/ZSeven-W/openpencil/issues",
        "https://github.com/ZSeven-W/openpencil#readme",
    ]
    .get(index)
    .copied()
}
pub(super) fn controls(state: &EditorState, l: Layout, step: usize, items: &mut Vec<Control>) {
    match step {
        1 => {
            for (i, agent) in [AgentProvider::ClaudeCode, AgentProvider::CodexCli]
                .into_iter()
                .enumerate()
            {
                add(
                    items,
                    Action::Connect(agent),
                    l.body(-286. + i as f32 * 304., 246., 268., 162.),
                    agent.name(),
                );
            }
            for (i, (preset, label)) in PRESETS.iter().enumerate() {
                add(
                    items,
                    Action::Preset(*preset),
                    l.body(-380. + i as f32 * 129., 527., 117., 47.),
                    *label,
                );
            }
            add(
                items,
                Action::Settings(AgentSettingsTab::Agents),
                l.body(-72., 610., 144., 32.),
                "Agent settings",
            );
        }
        2 => {
            for (i, client) in CLIENTS.iter().enumerate() {
                add(
                    items,
                    Action::Mcp(*client),
                    l.body(
                        -380. + (i % 4) as f32 * 196.,
                        279. + (i / 4) as f32 * 173.,
                        172.,
                        127.,
                    ),
                    client.label(),
                );
            }
            add(
                items,
                Action::ShowConfig,
                l.body(259., 674., 121., 29.),
                if state.editor_ui.welcome.config_expanded {
                    "Hide MCP config"
                } else {
                    "Show MCP config"
                },
            );
        }
        6 => {
            for (i, label) in SOCIAL.iter().enumerate() {
                add(
                    items,
                    Action::Community(i),
                    l.body(-480. + i as f32 * 328., 355., 305., 205.),
                    *label,
                );
            }
        }
        _ => {}
    }
}

fn body_text(
    b: &mut dyn RenderBackend,
    l: Layout,
    value: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    px: f32,
    bold: bool,
    centered: bool,
) {
    text(
        b,
        value,
        l.body(x, y, w, h),
        px * l.s,
        if bold { 605 } else { 460 },
        if bold { INK } else { SUB },
        centered,
    );
}

pub(super) fn paint(b: &mut dyn RenderBackend, l: Layout, step: usize) {
    let title = l.body(-630., 102., 1260., 60.);
    text(b, TITLES[step], title, 40. * l.s, 640, INK, true);
    body_text(
        b,
        l,
        SUBTITLES[step],
        -560.,
        169.,
        1120.,
        31.,
        17.,
        false,
        true,
    );
    match step {
        1 => {
            body_text(
                b,
                l,
                "More ways to connect",
                -380.,
                456.,
                760.,
                33.,
                20.,
                true,
                true,
            );
            body_text(
                b,
                l,
                "Use your own API key with a supported provider.",
                -380.,
                490.,
                760.,
                26.,
                14.,
                false,
                true,
            );
        }
        2 => {
            body_text(
                b,
                l,
                "where to enable MCP for your design-to-code workflow.",
                -500.,
                195.,
                1000.,
                28.,
                17.,
                false,
                true,
            );
            body_text(
                b,
                l,
                "OpenPencil sets up MCP in the tools you enable.",
                -380.,
                599.,
                760.,
                28.,
                13.,
                false,
                false,
            );
            let line = l.body(-380., 651., 760., 1.);
            b.fill_rect(line, BORDER);
            body_text(
                b,
                l,
                "〉_   Connect another MCP client",
                -380.,
                669.,
                580.,
                38.,
                15.,
                true,
                false,
            );
            body_text(b,l,"Paste the configuration into your tool’s MCP server settings to connect it to OpenPencil.",-380.,711.,740.,27.,13.,false,false);
        }
        3 => features(b, l),
        4 | 5 => cards(b, l, step),
        _ => {}
    }
}

const GROUPS: [&str; 3] = [
    "Create every detail",
    "Build with structure",
    "Feel right at home",
];
const FEATURES: [[(Icon, &str, &str); 7]; 3] = [
    [
        (Icon::Pen, "Pen tool", "Draw paths, edit curves, paste SVG."),
        (
            Icon::Palette,
            "Gradients",
            "Linear, radial, angular and mesh.",
        ),
        (
            Icon::Sparkles,
            "Shaders",
            "Real-time textures and visual effects.",
        ),
        (Icon::Circle, "Effects", "Stack shadows and blurs your way."),
        (
            Icon::Maximize,
            "Scale",
            "Resize text, strokes and effects together.",
        ),
        (
            Icon::LayoutGrid,
            "Pixel grid",
            "Snap to pixels and half-pixels.",
        ),
        (Icon::Link, "Snapping", "Align edges, centers and spacing."),
    ],
    [
        (
            Icon::Rows3,
            "Flex layout",
            "Fill, hug, align and position freely.",
        ),
        (
            Icon::Component,
            "Components",
            "Reusable symbols with overrides.",
        ),
        (
            Icon::Frame,
            "Component slots",
            "Flexible content in every instance.",
        ),
        (
            Icon::Library,
            "UI libraries",
            "Share component sets across files.",
        ),
        (
            Icon::LayoutDashboard,
            "Variables",
            "Reuse colors, spacing and type.",
        ),
        (
            Icon::Layers,
            "Layers panel",
            "Group, rename, reorder and hide.",
        ),
        (
            Icon::BookOpen,
            "Built-in design skills",
            "Built-in guidance for better design.",
        ),
    ],
    [
        (
            Icon::Compass,
            "Smooth performance",
            "Pan, zoom and edit thousands of layers.",
        ),
        (
            Icon::LayoutGrid,
            "Familiar shortcuts",
            "The keys you know from Figma & Sketch.",
        ),
        (
            Icon::Frame,
            "Measurements",
            "Exact distances, just a hover away.",
        ),
        (
            Icon::Braces,
            "Open design format (.pen)",
            "An open format agents can work with.",
        ),
        (
            Icon::ArrowDown,
            "Export at any size",
            "PDF, PNG, JPEG and WEBP.",
        ),
        (
            Icon::Play,
            "Slides & presentations",
            "Build decks, organize and present.",
        ),
        (
            Icon::Link,
            "Share your work",
            "Share the latest version with a link.",
        ),
    ],
];

fn features(b: &mut dyn RenderBackend, l: Layout) {
    for (col, rows) in FEATURES.iter().enumerate() {
        let x = -600. + col as f32 * 409.;
        art::feature(b, l.body(x, 230., 382., 181.), col, l.s);
        body_text(b, l, GROUPS[col], x, 424., 382., 29., 16., true, false);
        for (i, (kind, title, detail)) in rows.iter().enumerate() {
            let y = 466. + i as f32 * 57.;
            icon(
                b,
                *kind,
                center(l.body(x, y + 5., 16., 16.)),
                14. * l.s,
                INK,
            );
            body_text(b, l, title, x + 26., y, 354., 24., 14.5, true, false);
            body_text(
                b,
                l,
                detail,
                x + 26.,
                y + 23.,
                355.,
                20.,
                12.5,
                false,
                false,
            );
        }
    }
    body_text(
        b,
        l,
        "And there’s more to discover on your canvas.",
        -450.,
        871.,
        900.,
        29.,
        13.,
        false,
        true,
    );
}

const IMPORT: [(&str, &str, &str, &str); 3] = [
    (
        "Using the built-in browser",
        "Import any webpage seamlessly.",
        "",
        "Open Browser → Import to canvas",
    ),
    (
        "Using Chrome extension",
        "Open a website in Chrome",
        "and bring it onto your canvas.",
        "Use the OpenPencil Chrome extension",
    ),
    (
        "Using Figma import",
        "Drop .fig files onto the canvas,",
        "or copy and paste from Figma.",
        "Your existing designs, ready to edit",
    ),
];
const CODE: [(&str, &str, &str, &str); 3] = [
    (
        "Work in your repository",
        "Keep designs and source together",
        "in your local project.",
        "Open a project or an existing file",
    ),
    (
        "Import HTML via browser",
        "Bring a running page onto the canvas",
        "and keep editing its layers.",
        "Open Browser → Import to canvas",
    ),
    (
        "Export HTML instantly",
        "Select a design and export the HTML",
        "for your application.",
        "Code → Export HTML",
    ),
];
fn cards(b: &mut dyn RenderBackend, l: Layout, step: usize) {
    let set = if step == 4 { IMPORT } else { CODE };
    // Centre the cards in the space between the fixed header and footer.
    let y = (260. + ((l.h - 860.) * 0.63).clamp(0., 172.)).min(431.);
    for (i, (name, line1, line2, foot)) in set.iter().enumerate() {
        let x = -600. + i as f32 * 409.;
        let card = l.body(x, y, 382., 387.);
        surface(b, card, 14. * l.s, PANEL);
        body_text(b, l, name, x + 8., y + 22., 366., 37., 20., true, true);
        let image = l.body(x + 1., y + 79., 380., 177.);
        if step == 4 {
            art::import_art(b, image, i, l.s);
        } else {
            icon(
                b,
                [Icon::GitBranch, Icon::Globe, Icon::Braces][i],
                center(image),
                87. * l.s,
                SUB,
            );
        }
        body_text(b, l, line1, x + 8., y + 276., 366., 27., 15., false, true);
        body_text(b, l, line2, x + 8., y + 300., 366., 27., 15., false, true);
        body_text(b, l, foot, x + 8., y + 343., 366., 27., 12., false, true);
    }
}
