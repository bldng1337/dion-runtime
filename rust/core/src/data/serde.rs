#[cfg(test)]
mod test {
    use std::collections::{HashMap, HashSet};

    use crate::data::{
        action::{Action, EventData, EventResult, Interaction, PopupAction, SlotValue, ToastKind},
        activity::EntryActivity,
        auth::{Account, AuthCreds, AuthData},
        custom_ui::{
            Alignment, ColorToken, ContainerType, CustomUI, DropdownItem, EdgeInsets, Subscription,
            SubscriptionSource, TimestampType,
        },
        extension::{ExtensionData, ExtensionType, SourceOpenType},
        extension_manager::ExtensionManagerData,
        extension_repo::{ExtensionKind, ExtensionRepo, RemoteExtension, RemoteExtensionResult},
        library::{EntryImport, ImportResult, LibraryEntry, TrackStatus},
        permission::Permission,
        settings::{DropdownOption, Setting, SettingKind, SettingValue, SettingsUI},
        source::{
            Chapter, ChapterKind, Entry, EntryDetailed, EntryDetailedResult, EntryId, EntryList,
            EntryListResult, Episode, EpisodeId, ImageListAudio, Link, MediaType, MixedContent,
            Paragraph, ReleaseStatus, Source, SourceResult, SourceType, StreamSource, Subtitles,
        },
    };

    use chrono::TimeZone;
    use serde_json::{self, to_string_pretty};
    use std::fs;

    const PATH: &str = "../../tests/jsondata";

    // ============================================================================
    // ACTION MODULE GENERATORS
    // ============================================================================

    fn generate_link() -> Link {
        Link {
            url: "https://example.com".to_string(),
            header: Some(HashMap::from([(
                "User-Agent".to_string(),
                "Mozilla/5.0".to_string(),
            )])),
        }
    }

    fn generate_link_simple() -> Link {
        Link {
            url: "https://simple.com".to_string(),
            header: None,
        }
    }

    fn generate_custom_ui_text() -> CustomUI {
        CustomUI::Text {
            text: "Test text".to_string(),
            style: None,
        }
    }

    fn generate_custom_ui_button() -> CustomUI {
        CustomUI::Button {
            label: "Test Button".to_string(),
            on_click: Some(Box::new(Interaction::Invoke {
                handler: "button_trigger".to_string(),
                payload: "{}".to_string(),
            })),
            button_type: None,
            color: None,
        }
    }

    fn generate_all_popup_actions() -> Vec<PopupAction> {
        vec![
            PopupAction {
                label: "Open Link".to_string(),
                onclick: Box::new(Action::OpenBrowser {
                    url: "https://example.com".to_string(),
                }),
            },
            PopupAction {
                label: "Show Popup".to_string(),
                onclick: Box::new(Action::Popup {
                    title: "Test Popup".to_string(),
                    content: Box::new(generate_custom_ui_text()),
                    actions: vec![],
                }),
            },
            PopupAction {
                label: "Navigate".to_string(),
                onclick: Box::new(Action::Nav {
                    title: "Test Nav".to_string(),
                    content: Box::new(generate_custom_ui_text()),
                }),
            },
            PopupAction {
                label: "Show Toast".to_string(),
                onclick: Box::new(Action::ShowToast {
                    message: "Hello".to_string(),
                    kind: ToastKind::Info,
                }),
            },
        ]
    }

    fn generate_all_actions() -> Vec<Action> {
        vec![
            Action::OpenBrowser {
                url: "https://example.com".to_string(),
            },
            Action::Popup {
                title: "Test Popup".to_string(),
                content: Box::new(generate_custom_ui_text()),
                actions: vec![],
            },
            Action::Popup {
                title: "Popup with Actions".to_string(),
                content: Box::new(generate_custom_ui_button()),
                actions: generate_all_popup_actions(),
            },
            Action::Nav {
                title: "Test Nav".to_string(),
                content: Box::new(generate_custom_ui_text()),
            },
            Action::PopView,
            Action::JobProgress {
                job: "sync".to_string(),
                status: "Syncing 1/2".to_string(),
                progress: Some(0.5),
            },
            Action::JobProgress {
                job: "sync".to_string(),
                status: String::new(),
                progress: None,
            },
            Action::ShowToast {
                message: "Hello".to_string(),
                kind: ToastKind::Success,
            },
        ]
    }

    fn generate_all_interactions() -> Vec<Interaction> {
        vec![
            Interaction::Invoke {
                handler: "trigger_name".to_string(),
                payload: "{}".to_string(),
            },
            Interaction::WriteKey {
                key: "search_query".to_string(),
                value: "hi".to_string(),
            },
        ]
    }

    fn generate_all_event_data() -> Vec<EventData> {
        vec![
            EventData::LoadSlot {
                handler: "slot_handler".to_string(),
                static_data: "{}".to_string(),
                values: HashMap::from([
                    (
                        "status".to_string(),
                        SlotValue::Setting {
                            value: SettingValue::String {
                                data: "active".to_string(),
                            },
                        },
                    ),
                    (
                        "query".to_string(),
                        SlotValue::Store {
                            key: "search_query".to_string(),
                            value: "test".to_string(),
                        },
                    ),
                ]),
            },
            EventData::LoadPage {
                handler: "feed_handler".to_string(),
                data: "{}".to_string(),
                page: 0,
            },
            EventData::LoadPage {
                handler: "feed_handler".to_string(),
                data: "{}".to_string(),
                page: 1,
            },
            EventData::Invoke {
                handler: "trigger_name".to_string(),
                payload: "{}".to_string(),
            },
        ]
    }

    fn generate_all_event_results() -> Vec<EventResult> {
        vec![
            EventResult::SlotContent {
                customui: generate_custom_ui_text(),
            },
            EventResult::SlotContent {
                customui: generate_custom_ui_button(),
            },
            EventResult::FeedPage {
                items: vec![generate_custom_ui_text()],
                has_more: true,
            },
            EventResult::FeedPage {
                items: vec![generate_custom_ui_text(), generate_custom_ui_button()],
                has_more: false,
            },
            EventResult::FeedPage {
                items: vec![],
                has_more: false,
            },
        ]
    }

    // ============================================================================
    // ACTIVITY MODULE GENERATORS
    // ============================================================================

    fn generate_all_entry_activities() -> Vec<EntryActivity> {
        vec![
            EntryActivity::EpisodeActivity { progress: 0 },
            EntryActivity::EpisodeActivity { progress: 50 },
            EntryActivity::EpisodeActivity { progress: 100 },
            EntryActivity::RatingActivity { rating: Some(0.7) },
            EntryActivity::RatingActivity { rating: None },
            EntryActivity::NoteActivity {
                note: Some("Great so far".to_string()),
            },
            EntryActivity::NoteActivity { note: None },
            EntryActivity::StatusActivity {
                status: Some(TrackStatus::Completed),
            },
            EntryActivity::StatusActivity { status: None },
        ]
    }

    // ============================================================================
    // AUTH MODULE GENERATORS
    // ============================================================================

    fn generate_all_auth_data() -> Vec<AuthData> {
        vec![
            AuthData::Cookie {
                loginpage: "https://login.example.com".to_string(),
                logonpage: "https://logon.example.com".to_string(),
            },
            AuthData::ApiKey,
            AuthData::UserPass,
            AuthData::OAuth {
                authorization_url: "https://auth.example.com".to_string(),
                token_url: Some("https://token.example.com".to_string()),
                client_id: "client_id_123".to_string(),
                client_secret: Some("client_secret_abc".to_string()),
                scope: Some("Some, Scope".to_string()),
            },
            AuthData::OAuth {
                authorization_url: "https://auth2.example.com".to_string(),
                token_url: None,
                client_id: "client_id_456".to_string(),
                client_secret: None,
                scope: Some("read write".to_string()),
            },
        ]
    }

    fn generate_all_accounts() -> Vec<Account> {
        vec![
            Account {
                domain: "example.com".to_string(),
                user_name: None,
                cover: None,
                auth: AuthData::Cookie {
                    loginpage: "https://login".to_string(),
                    logonpage: "https://logon".to_string(),
                },
                creds: None,
            },
            Account {
                domain: "test.com".to_string(),
                user_name: Some("test_user".to_string()),
                cover: None,
                auth: AuthData::ApiKey,
                creds: None,
            },
            Account {
                domain: "demo.com".to_string(),
                user_name: Some("demo_user".to_string()),
                cover: Some("https://cover.jpg".to_string()),
                auth: AuthData::UserPass,
                creds: Some(AuthCreds::ApiKey {
                    key: "SomeKey".to_string(),
                }),
            },
            Account {
                domain: "demo.com".to_string(),
                user_name: Some("demo_user".to_string()),
                cover: Some("https://cover.jpg".to_string()),
                auth: AuthData::UserPass,
                creds: Some(AuthCreds::UserPass {
                    password: "password123".to_string(),
                    username: "demo_user".to_string(),
                }),
            },
            Account {
                domain: "demo.com".to_string(),
                user_name: Some("demo_user".to_string()),
                cover: Some("https://cover.jpg".to_string()),
                auth: AuthData::UserPass,
                creds: Some(AuthCreds::Cookies {
                    cookies: HashMap::from([(
                        "session".to_string(),
                        vec!["cookie_value".to_string()],
                    )]),
                }),
            },
        ]
    }

    // ============================================================================
    // CUSTOM UI MODULE GENERATORS
    // ============================================================================

    fn generate_entry_for_ui() -> Entry {
        Entry {
            id: EntryId {
                uid: "entry_uid".to_string(),
                iddata: Some("test_iddata".to_string()),
            },
            url: "https://entry".to_string(),
            title: "Test Entry".to_string(),
            media_type: MediaType::Video,
            cover: Some(generate_link()),
            author: Some(vec!["Test Author".to_string()]),
            rating: Some(4.5),
            views: Some(1000.0),
            length: Some(3600),
        }
    }

    fn generate_all_timestamp_types() -> Vec<TimestampType> {
        vec![TimestampType::Relative, TimestampType::Absolute]
    }

    fn generate_all_subscriptions() -> Vec<Subscription> {
        vec![
            Subscription {
                source: SubscriptionSource::Store,
                key: "search_query".to_string(),
                state_key: "query".to_string(),
            },
            Subscription {
                source: SubscriptionSource::Setting {
                    kind: SettingKind::Extension,
                },
                key: "repeat".to_string(),
                state_key: "repeat".to_string(),
            },
            Subscription {
                source: SubscriptionSource::EntrySetting,
                key: "entry-1:bind".to_string(),
                state_key: "bound".to_string(),
            },
        ]
    }

    fn generate_all_subscription_sources() -> Vec<SubscriptionSource> {
        vec![
            SubscriptionSource::Store,
            SubscriptionSource::Setting {
                kind: SettingKind::Extension,
            },
            SubscriptionSource::EntrySetting,
        ]
    }

    fn generate_all_custom_uis() -> Vec<CustomUI> {
        vec![
            CustomUI::Text {
                text: "Test text".to_string(),
                style: None,
            },
            CustomUI::Text {
                text: "Another text".to_string(),
                style: None,
            },
            CustomUI::Image {
                image: generate_link(),
                width: None,
                height: None,
            },
            CustomUI::Image {
                image: generate_link_simple(),
                width: Some(100),
                height: Some(100),
            },
            CustomUI::Image {
                image: generate_link(),
                width: Some(200),
                height: None,
            },
            CustomUI::Link {
                link: "https://link.com".to_string(),
                label: None,
            },
            CustomUI::Link {
                link: "https://another.com".to_string(),
                label: Some("Click Here".to_string()),
            },
            CustomUI::Timestamp {
                timestamp: chrono::Utc.timestamp_opt(1234567890, 0).single().unwrap(),
                display: TimestampType::Relative,
            },
            CustomUI::Timestamp {
                timestamp: chrono::DateTime::parse_from_rfc3339("2023-12-01T00:00:00Z")
                    .unwrap()
                    .with_timezone(&chrono::Utc),
                display: TimestampType::Absolute,
            },
            CustomUI::EntryCard {
                entry: generate_entry_for_ui(),
            },
            CustomUI::Card {
                image: generate_link(),
                top: Box::new(generate_custom_ui_text()),
                bottom: Box::new(generate_custom_ui_button()),
                on_click: None,
            },
            CustomUI::Spinner,
            CustomUI::Feed {
                handler: "feed_handler".to_string(),
                data: "feed_data".to_string(),
            },
            CustomUI::Button {
                label: "Click Me".to_string(),
                on_click: None,
                button_type: None,
                color: None,
            },
            CustomUI::Button {
                label: "Open Link".to_string(),
                on_click: Some(Box::new(Interaction::Invoke {
                    handler: "open_link".to_string(),
                    payload: "{}".to_string(),
                })),
                button_type: None,
                color: None,
            },
            CustomUI::InlineSetting {
                setting_id: "setting_1".to_string(),
                setting_kind: SettingKind::Extension,
                on_commit: None,
            },
            CustomUI::InlineSetting {
                setting_id: "setting_2".to_string(),
                setting_kind: SettingKind::Extension,
                on_commit: Some(Box::new(Interaction::WriteKey {
                    key: "search_query".to_string(),
                    value: "".to_string(),
                })),
            },
            CustomUI::Slot {
                handler: "slot_handler".to_string(),
                child: Box::new(generate_custom_ui_text()),
                static_data: "{}".to_string(),
                subscriptions: vec![],
            },
            CustomUI::Slot {
                handler: "slot_with_subs".to_string(),
                child: Box::new(CustomUI::Spinner),
                static_data: "{\"entryId\":\"e1\"}".to_string(),
                subscriptions: generate_all_subscriptions(),
            },
            CustomUI::Column {
                children: vec![generate_custom_ui_text(), generate_custom_ui_button()],
                main_axis_alignment: None,
                cross_axis_alignment: None,
                main_axis_size: None,
                scrollable: true,
            },
            CustomUI::Column {
                children: vec![],
                main_axis_alignment: None,
                cross_axis_alignment: None,
                main_axis_size: None,
                scrollable: true,
            },
            CustomUI::Row {
                children: vec![generate_custom_ui_text()],
                main_axis_alignment: None,
                cross_axis_alignment: None,
                main_axis_size: None,
                scrollable: true,
            },
            CustomUI::Row {
                children: vec![generate_custom_ui_text(), generate_custom_ui_button()],
                main_axis_alignment: None,
                cross_axis_alignment: None,
                main_axis_size: None,
                scrollable: true,
            },
            CustomUI::TextInput {
                on_change: Some(Box::new(Interaction::WriteKey {
                    key: "search_query".to_string(),
                    value: "".to_string(),
                })),
                debounce_ms: Some(250),
                initial: Some("initial query".to_string()),
                on_commit: None,
            },
            CustomUI::TextInput {
                on_change: None,
                debounce_ms: None,
                initial: None,
                on_commit: Some(Box::new(Interaction::Invoke {
                    handler: "commit_handler".to_string(),
                    payload: "{}".to_string(),
                })),
            },
            // --- Layout primitives ---
            CustomUI::Padding {
                padding: EdgeInsets {
                    left: Some(8.0),
                    top: Some(4.0),
                    right: Some(8.0),
                    bottom: Some(4.0),
                },
                child: Box::new(generate_custom_ui_text()),
            },
            CustomUI::Container {
                child: Box::new(generate_custom_ui_text()),
                container_type: Some(ContainerType::Filled),
                color: Some(ColorToken::SurfaceContainer),
                border_color: None,
                padding: Some(EdgeInsets {
                    left: Some(12.0),
                    top: Some(6.0),
                    right: Some(12.0),
                    bottom: Some(6.0),
                }),
                width: None,
                height: None,
                alignment: None,
                emphasized: None,
            },
            CustomUI::Clickable {
                child: Box::new(generate_custom_ui_text()),
                on_click: Some(Box::new(Interaction::Invoke {
                    handler: "click_handler".to_string(),
                    payload: "{}".to_string(),
                })),
                on_long_click: None,
            },
            CustomUI::Expanded {
                child: Box::new(generate_custom_ui_text()),
                flex: 1,
            },
            CustomUI::SizedBox {
                width: Some(16.0),
                height: None,
                child: None,
            },
            CustomUI::Spacer { flex: 1 },
            CustomUI::Wrap {
                children: vec![generate_custom_ui_text(), generate_custom_ui_button()],
                spacing: Some(4.0),
                run_spacing: Some(4.0),
                alignment: None,
            },
            CustomUI::Center {
                child: Box::new(generate_custom_ui_text()),
            },
            CustomUI::Align {
                alignment: Alignment::CenterLeft,
                child: Box::new(generate_custom_ui_text()),
            },
            CustomUI::Stack {
                children: vec![generate_custom_ui_text(), generate_custom_ui_button()],
                alignment: None,
                fit: None,
            },
            CustomUI::Divider,
            // --- Dion-themed container widgets ---
            CustomUI::ListTile {
                leading: None,
                title: Some(Box::new(generate_custom_ui_text())),
                subtitle: None,
                trailing: None,
                on_click: None,
                on_long_click: None,
            },
            CustomUI::Badge {
                child: Box::new(generate_custom_ui_text()),
                color: None,
            },
            // --- Display primitives ---
            CustomUI::FoldableText {
                text: "A long body of text that may be collapsed.".to_string(),
                max_lines: 3,
                style: None,
                animate: true,
            },
            CustomUI::StarDisplay {
                fill: 0.75,
                max_stars: 5,
            },
            CustomUI::Dropdown {
                items: vec![
                    DropdownItem {
                        value: "one".to_string(),
                        label: "One".to_string(),
                    },
                    DropdownItem {
                        value: "two".to_string(),
                        label: "Two".to_string(),
                    },
                ],
                initial_value: Some("one".to_string()),
                on_change: Some(Box::new(Interaction::Invoke {
                    handler: "dropdown_change".to_string(),
                    payload: "{}".to_string(),
                })),
            },
        ]
    }

    // ============================================================================
    // EXTENSION MODULE GENERATORS
    // ============================================================================

    fn generate_all_media_types() -> Vec<MediaType> {
        vec![
            MediaType::Video,
            MediaType::Comic,
            MediaType::Audio,
            MediaType::Book,
            MediaType::Unknown,
        ]
    }

    fn generate_all_source_types() -> Vec<SourceType> {
        vec![
            SourceType::Epub,
            SourceType::Pdf,
            SourceType::Imagelist,
            SourceType::Video,
            SourceType::Audio,
            SourceType::Paragraphlist,
        ]
    }

    fn generate_all_source_open_types() -> Vec<SourceOpenType> {
        vec![SourceOpenType::Download, SourceOpenType::Stream]
    }

    fn generate_all_extension_types() -> Vec<ExtensionType> {
        vec![
            ExtensionType::EntryProvider {
                has_search: true,
                has_sources: true,
            },
            ExtensionType::EntryProvider {
                has_search: false,
                has_sources: true,
            },
            ExtensionType::EntryProvider {
                has_search: true,
                has_sources: false,
            },
            ExtensionType::SourceProcessor {
                sourcetypes: HashSet::from([SourceType::Pdf]),
                opentype: HashSet::from([SourceOpenType::Download]),
            },
            ExtensionType::SourceProcessor {
                sourcetypes: HashSet::from([SourceType::Video]),
                opentype: HashSet::from([SourceOpenType::Stream]),
            },
            ExtensionType::SourceProcessor {
                sourcetypes: HashSet::from([SourceType::Epub, SourceType::Pdf]),
                opentype: HashSet::from([SourceOpenType::Download, SourceOpenType::Stream]),
            },
            ExtensionType::EntryProcessor {
                trigger_map_entry: true,
                trigger_on_entry_activity: true,
            },
            ExtensionType::EntryProcessor {
                trigger_map_entry: false,
                trigger_on_entry_activity: false,
            },
            ExtensionType::URLHandler {
                url_patterns: vec!["https://example.com/*".to_string()],
            },
            ExtensionType::URLHandler {
                url_patterns: vec![
                    "https://site1.com/*".to_string(),
                    "https://site2.com/*".to_string(),
                ],
            },
        ]
    }

    fn generate_all_extension_data() -> Vec<ExtensionData> {
        vec![
            ExtensionData {
                id: "test_id_1".to_string(),
                name: "Test Extension 1".to_string(),
                url: "https://ext1".to_string(),
                icon: "icon1.png".to_string(),
                desc: None,
                author: vec![],
                tags: vec![],
                lang: vec![],
                nsfw: false,
                media_type: HashSet::from([MediaType::Video]),
                extension_type: HashSet::from([ExtensionType::EntryProvider {
                    has_search: true,
                    has_sources: true,
                }]),
                repo: None,
                version: "1.0".to_string(),
                license: "MIT".to_string(),
                compatible: true,
                permissions: None,
            },
            ExtensionData {
                id: "test_id_2".to_string(),
                name: "Test Extension 2".to_string(),
                url: "https://ext2".to_string(),
                icon: "icon2.png".to_string(),
                desc: Some("Test description".to_string()),
                author: vec!["Author 1".to_string(), "Author 2".to_string()],
                tags: vec!["tag1".to_string(), "tag2".to_string()],
                lang: vec!["en".to_string(), "ja".to_string()],
                nsfw: false,
                media_type: HashSet::from([MediaType::Comic, MediaType::Book]),
                extension_type: HashSet::from([ExtensionType::SourceProcessor {
                    sourcetypes: HashSet::from([SourceType::Pdf]),
                    opentype: HashSet::from([SourceOpenType::Download]),
                }]),
                repo: Some("https://repo".to_string()),
                version: "2.0".to_string(),
                license: "Apache-2.0".to_string(),
                compatible: true,
                permissions: Some(vec![
                    Permission::Network {
                        domains: vec!["example.com".to_string(), "cdn.example.com".to_string()],
                    },
                    Permission::Storage {
                        path: "/downloads".to_string(),
                        write: true,
                    },
                ]),
            },
            ExtensionData {
                id: "test_id_3".to_string(),
                name: "NSFW Extension".to_string(),
                url: "https://ext3".to_string(),
                icon: "icon3.png".to_string(),
                desc: Some("NSFW content".to_string()),
                author: vec!["NSFW Author".to_string()],
                tags: vec!["nsfw".to_string()],
                lang: vec!["en".to_string()],
                nsfw: true,
                media_type: HashSet::from([MediaType::Video, MediaType::Audio]),
                extension_type: HashSet::from([ExtensionType::EntryProvider {
                    has_search: false,
                    has_sources: true,
                }]),
                repo: None,
                version: "1.5".to_string(),
                license: "GPL-3.0".to_string(),
                compatible: false,
                permissions: None,
            },
        ]
    }

    // ============================================================================
    // EXTENSION MANAGER MODULE GENERATORS
    // ============================================================================

    fn generate_all_extension_manager_data() -> Vec<ExtensionManagerData> {
        vec![
            ExtensionManagerData {
                name: "Test Manager".to_string(),
                icon: None,
                repo: None,
                api_version: 1,
            },
            ExtensionManagerData {
                name: "Manager with Icon".to_string(),
                icon: Some("manager_icon.png".to_string()),
                repo: None,
                api_version: 2,
            },
            ExtensionManagerData {
                name: "Full Manager".to_string(),
                icon: Some("full_icon.png".to_string()),
                repo: Some("https://repo.example.com".to_string()),
                api_version: 1,
            },
        ]
    }

    // ============================================================================
    // EXTENSION REPO MODULE GENERATORS
    // ============================================================================

    fn generate_all_remote_extensions() -> Vec<RemoteExtension> {
        vec![
            RemoteExtension {
                remote_id: "remote_id_1".to_string(),
                id: "ext_id_1".to_string(),
                name: "Remote Extension 1".to_string(),
                url: "https://ext1".to_string(),
                cover: None,
                version: "1.0".to_string(),
                compatible: true,
                permissions: None,
                authors: vec!["Author One".to_string()],
                lang: vec!["en".to_string()],
                tags: vec!["tag1".to_string()],
                nsfw: false,
                media_type: HashSet::from([MediaType::Book]),
                extension_kinds: vec![ExtensionKind::EntryProvider],
            },
            RemoteExtension {
                remote_id: "remote_id_2".to_string(),
                id: "ext_id_2".to_string(),
                name: "Remote Extension 2".to_string(),
                url: "https://ext2".to_string(),
                cover: Some(Link {
                    url: "https://cover.jpg".to_string(),
                    header: Some(HashMap::from([(
                        "User-Agent".to_string(),
                        "Mozilla/5.0".to_string(),
                    )])),
                }),
                version: "2.0".to_string(),
                compatible: true,
                permissions: Some(vec![Permission::Network {
                    domains: vec!["example.com".to_string()],
                }]),
                authors: vec!["Author Two".to_string(), "Author Three".to_string()],
                lang: vec!["en".to_string(), "ja".to_string()],
                tags: vec![],
                nsfw: true,
                media_type: HashSet::from([MediaType::Comic, MediaType::Video]),
                extension_kinds: vec![ExtensionKind::EntryProvider, ExtensionKind::SourceProcessor],
            },
            RemoteExtension {
                remote_id: "remote_id_3".to_string(),
                id: "ext_id_3".to_string(),
                name: "Incompatible Extension".to_string(),
                url: "https://ext3".to_string(),
                cover: None,
                version: "0.5".to_string(),
                compatible: false,
                permissions: None,
                authors: vec![],
                lang: vec!["ja".to_string()],
                tags: vec![],
                nsfw: false,
                // Processors/handlers don't declare media.
                media_type: HashSet::new(),
                extension_kinds: vec![ExtensionKind::EntryProcessor, ExtensionKind::UrlHandler],
            },
        ]
    }

    fn generate_all_extension_kinds() -> Vec<ExtensionKind> {
        vec![
            ExtensionKind::EntryProvider,
            ExtensionKind::SourceProcessor,
            ExtensionKind::EntryProcessor,
            ExtensionKind::UrlHandler,
        ]
    }

    fn generate_all_remote_extension_results() -> Vec<RemoteExtensionResult> {
        vec![
            RemoteExtensionResult {
                content: vec![],
                hasnext: None,
                length: None,
            },
            RemoteExtensionResult {
                content: vec![generate_all_remote_extensions()[0].clone()],
                hasnext: Some(true),
                length: Some(1),
            },
            RemoteExtensionResult {
                content: generate_all_remote_extensions(),
                hasnext: Some(false),
                length: Some(3),
            },
        ]
    }

    fn generate_all_extension_repos() -> Vec<ExtensionRepo> {
        vec![
            ExtensionRepo {
                remote_id: "repo_id_1".to_string(),
                name: "Test Repo".to_string(),
                description: "Test description".to_string(),
                url: "https://repo1.com".to_string(),
            },
            ExtensionRepo {
                remote_id: "repo_id_2".to_string(),
                name: "Community Repo".to_string(),
                description: "Community maintained extensions".to_string(),
                url: "https://repo2.com".to_string(),
            },
        ]
    }

    // ============================================================================
    // PERMISSION MODULE GENERATORS
    // ============================================================================

    fn generate_all_permissions() -> Vec<Permission> {
        vec![
            Permission::Storage {
                path: "/test/path".to_string(),
                write: false,
            },
            Permission::Storage {
                path: "/test/path".to_string(),
                write: true,
            },
            Permission::Storage {
                path: "/another/path".to_string(),
                write: true,
            },
            Permission::Network {
                domains: vec!["example.com".to_string()],
            },
            Permission::Network {
                domains: vec![
                    "example.com".to_string(),
                    "test.com".to_string(),
                    "demo.com".to_string(),
                ],
            },
            Permission::ActionPopup,
            Permission::ArbitraryNetwork,
            Permission::Library { write: false },
            Permission::Library { write: true },
            Permission::LibraryImport,
        ]
    }

    // ============================================================================
    // SETTINGS MODULE GENERATORS
    // ============================================================================

    fn generate_all_setting_kinds() -> Vec<SettingKind> {
        vec![SettingKind::Extension]
    }

    fn generate_all_setting_values() -> Vec<SettingValue> {
        vec![
            SettingValue::String {
                data: "test_value".to_string(),
            },
            SettingValue::String {
                data: "another_value".to_string(),
            },
            SettingValue::Number { data: 0.0 },
            SettingValue::Number { data: 42.5 },
            SettingValue::Boolean { data: true },
            SettingValue::Boolean { data: false },
            SettingValue::StringList {
                data: vec!["item1".to_string(), "item2".to_string()],
            },
            SettingValue::StringList { data: vec![] },
        ]
    }

    fn generate_all_dropdown_options() -> Vec<DropdownOption> {
        vec![
            DropdownOption {
                label: "Option 1".to_string(),
                value: "opt1".to_string(),
            },
            DropdownOption {
                label: "Option 2".to_string(),
                value: "opt2".to_string(),
            },
        ]
    }

    fn generate_all_settings_uis() -> Vec<SettingsUI> {
        vec![
            SettingsUI::CheckBox,
            SettingsUI::Slider {
                min: 0.0,
                max: 100.0,
                step: 1,
            },
            SettingsUI::Slider {
                min: -10.0,
                max: 10.0,
                step: 5,
            },
            SettingsUI::Dropdown {
                options: generate_all_dropdown_options(),
            },
            SettingsUI::Dropdown { options: vec![] },
            SettingsUI::Directory { write: false },
            SettingsUI::Directory { write: true },
            SettingsUI::Job {
                trigger: "sync".to_string(),
                description: Some("Pulls changes".to_string()),
            },
            SettingsUI::Job {
                trigger: "sync".to_string(),
                description: None,
            },
        ]
    }

    fn generate_all_settings() -> Vec<Setting> {
        vec![
            Setting {
                label: "Test Setting".to_string(),
                value: SettingValue::String {
                    data: "value1".to_string(),
                },
                default: SettingValue::String {
                    data: "default".to_string(),
                },
                visible: true,
                ui: Some(SettingsUI::CheckBox),
            },
            Setting {
                label: "Hidden Setting".to_string(),
                value: SettingValue::Boolean { data: false },
                default: SettingValue::Boolean { data: true },
                visible: false,
                ui: None,
            },
            Setting {
                label: "Slider Setting".to_string(),
                value: SettingValue::Number { data: 50.0 },
                default: SettingValue::Number { data: 0.0 },
                visible: true,
                ui: Some(SettingsUI::Slider {
                    min: 0.0,
                    max: 100.0,
                    step: 1,
                }),
            },
            Setting {
                label: "Dropdown Setting".to_string(),
                value: SettingValue::String {
                    data: "opt1".to_string(),
                },
                default: SettingValue::String {
                    data: "opt1".to_string(),
                },
                visible: true,
                ui: Some(SettingsUI::Dropdown {
                    options: generate_all_dropdown_options(),
                }),
            },
        ]
    }

    // ============================================================================
    // SOURCE MODULE GENERATORS
    // ============================================================================

    fn generate_all_links() -> Vec<Link> {
        vec![
            Link {
                url: "https://example.com".to_string(),
                header: None,
            },
            Link {
                url: "https://example.com".to_string(),
                header: Some(HashMap::from([(
                    "User-Agent".to_string(),
                    "Mozilla/5.0".to_string(),
                )])),
            },
            Link {
                url: "https://another.com".to_string(),
                header: Some(HashMap::from([
                    ("User-Agent".to_string(), "CustomAgent".to_string()),
                    ("Authorization".to_string(), "Bearer token123".to_string()),
                ])),
            },
        ]
    }

    fn generate_all_entry_ids() -> Vec<EntryId> {
        vec![
            EntryId {
                uid: "entry_uid_1".to_string(),
                iddata: None,
            },
            EntryId {
                uid: "entry_uid_2".to_string(),
                iddata: Some("iddata_1".to_string()),
            },
            EntryId {
                uid: "entry_uid_3".to_string(),
                iddata: Some("iddata_2".to_string()),
            },
        ]
    }

    fn generate_all_entries() -> Vec<Entry> {
        let links = generate_all_links();
        vec![
            Entry {
                id: generate_all_entry_ids()[0].clone(),
                url: "https://entry1.com".to_string(),
                title: "Entry 1".to_string(),
                media_type: MediaType::Video,
                cover: None,
                author: None,
                rating: None,
                views: None,
                length: None,
            },
            Entry {
                id: generate_all_entry_ids()[1].clone(),
                url: "https://entry2.com".to_string(),
                title: "Entry 2".to_string(),
                media_type: MediaType::Comic,
                cover: Some(links[0].clone()),
                author: Some(vec!["Author 1".to_string()]),
                rating: Some(4.5),
                views: Some(1000.0),
                length: Some(3600),
            },
            Entry {
                id: generate_all_entry_ids()[2].clone(),
                url: "https://entry3.com".to_string(),
                title: "Entry 3".to_string(),
                media_type: MediaType::Audio,
                cover: Some(links[1].clone()),
                author: Some(vec!["Author A".to_string(), "Author B".to_string()]),
                rating: Some(3.8),
                views: Some(500.0),
                length: Some(1800),
            },
            Entry {
                id: generate_all_entry_ids()[0].clone(),
                url: "https://entry4.com".to_string(),
                title: "Entry 4".to_string(),
                media_type: MediaType::Book,
                cover: None,
                author: None,
                rating: None,
                views: None,
                length: None,
            },
        ]
    }

    fn generate_all_entry_lists() -> Vec<EntryList> {
        let entries = generate_all_entries();
        vec![
            EntryList {
                content: vec![],
                hasnext: None,
                length: None,
            },
            EntryList {
                content: vec![entries[0].clone()],
                hasnext: Some(true),
                length: Some(1),
            },
            EntryList {
                content: entries.clone(),
                hasnext: Some(false),
                length: Some(4),
            },
        ]
    }

    fn generate_all_episode_ids() -> Vec<EpisodeId> {
        vec![
            EpisodeId {
                uid: "epi_uid_1".to_string(),
                iddata: None,
            },
            EpisodeId {
                uid: "epi_uid_2".to_string(),
                iddata: Some("epi_iddata_1".to_string()),
            },
        ]
    }

    fn generate_all_episodes() -> Vec<Episode> {
        let links = generate_all_links();
        vec![
            Episode {
                id: generate_all_episode_ids()[0].clone(),
                name: "Episode 1".to_string(),
                description: None,
                url: "https://episode1.com".to_string(),
                cover: None,
                timestamp: None,
                announced: None,
            },
            Episode {
                id: generate_all_episode_ids()[1].clone(),
                name: "Episode 2".to_string(),
                description: Some("Description for episode 2".to_string()),
                url: "https://episode2.com".to_string(),
                cover: Some(links[0].clone()),
                timestamp: chrono::Utc.timestamp_opt(1234567890, 0).single(),
                announced: None,
            },
            Episode {
                id: generate_all_episode_ids()[0].clone(),
                name: "Episode 3".to_string(),
                description: Some("Description for episode 3".to_string()),
                url: "https://episode3.com".to_string(),
                cover: Some(links[1].clone()),
                timestamp: chrono::DateTime::parse_from_rfc3339("2001-02-18T03:45:21Z")
                    .ok()
                    .map(|dt| dt.with_timezone(&chrono::Utc)),
                announced: Some(true),
            },
        ]
    }

    fn generate_all_release_statuses() -> Vec<ReleaseStatus> {
        vec![
            ReleaseStatus::Releasing,
            ReleaseStatus::Complete,
            ReleaseStatus::Unknown,
        ]
    }

    fn generate_all_entry_detailed() -> Vec<EntryDetailed> {
        let links = generate_all_links();
        let episodes = generate_all_episodes();
        vec![
            EntryDetailed {
                id: generate_all_entry_ids()[0].clone(),
                url: "https://detailed1.com".to_string(),
                titles: vec!["Title 1".to_string()],
                author: None,
                ui: None,
                meta: None,
                media_type: MediaType::Video,
                status: ReleaseStatus::Releasing,
                description: "Description 1".to_string(),
                language: "en".to_string(),
                cover: None,
                poster: None,
                episodes: vec![episodes[0].clone()],
                genres: None,
                rating: None,
                views: None,
                length: None,
            },
            EntryDetailed {
                id: generate_all_entry_ids()[1].clone(),
                url: "https://detailed2.com".to_string(),
                titles: vec!["Title 2".to_string(), "Alternative Title".to_string()],
                author: Some(vec!["Author 1".to_string()]),
                ui: Some(generate_custom_ui_text()),
                meta: Some(HashMap::from([
                    ("meta1".to_string(), "value1".to_string()),
                    ("meta2".to_string(), "value2".to_string()),
                ])),
                media_type: MediaType::Comic,
                status: ReleaseStatus::Complete,
                description: "Description 2".to_string(),
                language: "ja".to_string(),
                cover: Some(links[0].clone()),
                poster: Some(links[1].clone()),
                episodes: vec![episodes[1].clone()],
                genres: Some(vec!["Action".to_string(), "Adventure".to_string()]),
                rating: Some(4.5),
                views: Some(1000.0),
                length: Some(3600),
            },
            EntryDetailed {
                id: generate_all_entry_ids()[2].clone(),
                url: "https://detailed3.com".to_string(),
                titles: vec!["Title 3".to_string()],
                author: Some(vec!["Author A".to_string(), "Author B".to_string()]),
                ui: Some(generate_custom_ui_button()),
                meta: Some(HashMap::from([("single".to_string(), "meta".to_string())])),
                media_type: MediaType::Audio,
                status: ReleaseStatus::Unknown,
                description: "Description 3".to_string(),
                language: "en".to_string(),
                cover: Some(links[0].clone()),
                poster: None,
                episodes: episodes.clone(),
                genres: Some(vec!["Drama".to_string()]),
                rating: Some(3.8),
                views: Some(500.0),
                length: Some(1800),
            },
        ]
    }

    fn generate_all_entry_list_results() -> Vec<EntryListResult> {
        let lists = generate_all_entry_lists();
        let settings = generate_all_settings();
        vec![
            EntryListResult {
                entries: lists[0].clone(),
                settings: HashMap::new(),
            },
            EntryListResult {
                entries: lists[2].clone(),
                settings: HashMap::from([
                    ("filter".to_string(), settings[0].clone()),
                    ("sort".to_string(), settings[1].clone()),
                ]),
            },
        ]
    }

    fn generate_all_entry_detailed_results() -> Vec<EntryDetailedResult> {
        let detailed_entries = generate_all_entry_detailed();
        let settings = generate_all_settings();
        vec![
            EntryDetailedResult {
                entry: detailed_entries[0].clone(),
                settings: HashMap::new(),
            },
            EntryDetailedResult {
                entry: detailed_entries[1].clone(),
                settings: HashMap::from([("setting1".to_string(), settings[0].clone())]),
            },
            EntryDetailedResult {
                entry: detailed_entries[2].clone(),
                settings: HashMap::from([
                    ("setting1".to_string(), settings[0].clone()),
                    ("setting2".to_string(), settings[1].clone()),
                ]),
            },
        ]
    }

    fn generate_all_stream_sources() -> Vec<StreamSource> {
        let links = generate_all_links();
        vec![
            StreamSource {
                name: "Stream 1".to_string(),
                lang: "en".to_string(),
                url: links[0].clone(),
            },
            StreamSource {
                name: "Stream 2".to_string(),
                lang: "ja".to_string(),
                url: links[1].clone(),
            },
            StreamSource {
                name: "Stream 3".to_string(),
                lang: "es".to_string(),
                url: links[0].clone(),
            },
        ]
    }

    fn generate_all_subtitles() -> Vec<Subtitles> {
        let links = generate_all_links();
        vec![
            Subtitles {
                title: "English".to_string(),
                lang: "en".to_string(),
                url: links[0].clone(),
            },
            Subtitles {
                title: "Japanese".to_string(),
                lang: "ja".to_string(),
                url: links[1].clone(),
            },
        ]
    }

    fn generate_all_chapters() -> Vec<Chapter> {
        vec![
            Chapter {
                title: "Recap".to_string(),
                start: 0.0,
                end: Some(30.0),
                kind: Some(ChapterKind::Recap),
            },
            Chapter {
                title: "Opening".to_string(),
                start: 30.0,
                end: Some(120.0),
                kind: Some(ChapterKind::Intro),
            },
            Chapter {
                title: "Episode".to_string(),
                start: 120.0,
                end: None,
                kind: None,
            },
            Chapter {
                title: "Ending".to_string(),
                start: 1380.0,
                end: Some(1440.0),
                kind: Some(ChapterKind::Outro),
            },
            Chapter {
                title: "Preview".to_string(),
                start: 1440.0,
                end: Some(1470.0),
                kind: Some(ChapterKind::Preview),
            },
        ]
    }

    fn generate_all_image_list_audios() -> Vec<ImageListAudio> {
        let links = generate_all_links();
        vec![
            ImageListAudio {
                link: links[0].clone(),
                from: 0,
                to: 100,
            },
            ImageListAudio {
                link: links[1].clone(),
                from: 50,
                to: 200,
            },
        ]
    }

    fn generate_all_sources() -> Vec<Source> {
        let links = generate_all_links();
        let stream_sources = generate_all_stream_sources();
        let subtitles = generate_all_subtitles();
        let image_list_audios = generate_all_image_list_audios();
        vec![
            Source::Epub {
                link: links[0].clone(),
            },
            Source::Pdf {
                link: links[1].clone(),
            },
            Source::Imagelist {
                links: vec![links[0].clone(), links[1].clone()],
                audio: None,
            },
            Source::Imagelist {
                links: links.clone(),
                audio: Some(vec![image_list_audios[0].clone()]),
            },
            Source::Imagelist {
                links: vec![links[0].clone()],
                audio: Some(image_list_audios.clone()),
            },
            Source::Video {
                sources: vec![stream_sources[0].clone()],
                sub: vec![],
                chapters: None,
            },
            Source::Video {
                sources: stream_sources.clone(),
                sub: subtitles.clone(),
                chapters: Some(generate_all_chapters()),
            },
            Source::Audio {
                sources: vec![stream_sources[0].clone()],
                chapters: None,
            },
            Source::Audio {
                sources: stream_sources.clone(),
                chapters: Some(generate_all_chapters()),
            },
            Source::Paragraphlist {
                paragraphs: vec![
                    Paragraph::Text {
                        content: "Text paragraph".to_string(),
                        style: None,
                    },
                    Paragraph::CustomUI {
                        ui: Box::new(generate_custom_ui_text()),
                    },
                    Paragraph::Table {
                        columns: vec![
                            crate::data::source::Row {
                                cells: vec![Paragraph::Text {
                                    content: "Cell A".to_string(),
                                    style: None,
                                }],
                            },
                            crate::data::source::Row {
                                cells: vec![Paragraph::Text {
                                    content: "Cell B".to_string(),
                                    style: None,
                                }],
                            },
                        ],
                    },
                    Paragraph::Mixed {
                        content: vec![
                            MixedContent::Text {
                                content: "Some Content".to_string(),
                                style: None,
                            },
                            MixedContent::CustomUI {
                                ui: Box::new(generate_custom_ui_button()),
                            },
                            MixedContent::Table {
                                columns: vec![
                                    crate::data::source::Row {
                                        cells: vec![Paragraph::Text {
                                            content: "Cell A".to_string(),
                                            style: None,
                                        }],
                                    },
                                    crate::data::source::Row {
                                        cells: vec![Paragraph::Text {
                                            content: "Cell B".to_string(),
                                            style: None,
                                        }],
                                    },
                                ],
                            },
                        ],
                    },
                ],
                audio: None,
            },
            Source::Paragraphlist {
                paragraphs: vec![Paragraph::Text {
                    content: "Narrated paragraph".to_string(),
                    style: None,
                }],
                audio: Some(vec![image_list_audios[0].clone()]),
            },
        ]
    }

    fn generate_all_source_results() -> Vec<SourceResult> {
        let sources = generate_all_sources();
        let settings = generate_all_settings();
        vec![
            SourceResult {
                source: sources[0].clone(),
                settings: HashMap::new(),
            },
            SourceResult {
                source: sources[1].clone(),
                settings: HashMap::from([("source_setting".to_string(), settings[0].clone())]),
            },
            SourceResult {
                source: sources[2].clone(),
                settings: HashMap::from([
                    ("setting1".to_string(), settings[0].clone()),
                    ("setting2".to_string(), settings[1].clone()),
                ]),
            },
        ]
    }

    fn generate_all_paragraphs() -> Vec<Paragraph> {
        vec![
            Paragraph::Text {
                content: "Test paragraph".to_string(),
                style: None,
            },
            Paragraph::Text {
                content: "Another paragraph".to_string(),
                style: None,
            },
            Paragraph::CustomUI {
                ui: Box::new(generate_custom_ui_text()),
            },
            Paragraph::CustomUI {
                ui: Box::new(generate_custom_ui_button()),
            },
            Paragraph::Table {
                columns: vec![
                    crate::data::source::Row {
                        cells: vec![Paragraph::Text {
                            content: "Cell 1".to_string(),
                            style: None,
                        }],
                    },
                    crate::data::source::Row {
                        cells: vec![Paragraph::Text {
                            content: "Cell 2".to_string(),
                            style: None,
                        }],
                    },
                ],
            },
        ]
    }

    // ============================================================================
    // LIBRARY MODULE GENERATORS
    // ============================================================================

    fn generate_all_track_statuses() -> Vec<TrackStatus> {
        vec![
            TrackStatus::Current,
            TrackStatus::Completed,
            TrackStatus::Planning,
            TrackStatus::Paused,
            TrackStatus::Dropped,
        ]
    }

    fn generate_all_library_entries() -> Vec<LibraryEntry> {
        let entries = generate_all_entry_detailed();
        let settings = generate_all_settings();
        vec![
            LibraryEntry {
                entry: entries[0].clone(),
                settings: HashMap::new(),
                bound: false,
                rating: None,
                note: None,
                status: None,
                progress: 0,
            },
            LibraryEntry {
                entry: entries[1].clone(),
                settings: HashMap::from([("bound_media".to_string(), settings[0].clone())]),
                bound: true,
                rating: Some(0.85),
                note: Some("Rewatch".to_string()),
                status: Some(TrackStatus::Current),
                progress: 12,
            },
        ]
    }

    fn generate_all_entry_imports() -> Vec<EntryImport> {
        let entries = generate_all_entry_detailed();
        let settings = generate_all_settings();
        vec![
            EntryImport {
                entry: entries[0].clone(),
                settings: HashMap::new(),
                entry_settings: HashMap::new(),
                status: None,
                progress: None,
                rating: None,
            },
            EntryImport {
                entry: entries[1].clone(),
                settings: HashMap::from([("source".to_string(), settings[0].clone())]),
                entry_settings: HashMap::from([("bound_media".to_string(), settings[1].clone())]),
                status: Some(TrackStatus::Planning),
                progress: Some(3),
                rating: Some(0.5),
            },
        ]
    }

    fn generate_all_import_results() -> Vec<ImportResult> {
        let ids = generate_all_entry_ids();
        vec![
            ImportResult::Added { id: ids[0].clone() },
            ImportResult::Exists { id: ids[1].clone() },
            ImportResult::Failed {
                id: ids[0].clone(),
                error: "Entry has no title".to_string(),
            },
        ]
    }

    // ============================================================================
    // MAIN TEST FUNCTION
    // ============================================================================

    #[test]
    fn build_json_data() {
        fs::create_dir_all(PATH).unwrap();

        // action.rs types
        write_json_array("PopupAction", &generate_all_popup_actions());
        write_json_array("Action", &generate_all_actions());
        write_json_array("Interaction", &generate_all_interactions());
        write_json_array("EventData", &generate_all_event_data());
        write_json_array("EventResult", &generate_all_event_results());

        // activity.rs types
        write_json_array("EntryActivity", &generate_all_entry_activities());

        // auth.rs types
        write_json_array("AuthData", &generate_all_auth_data());
        write_json_array("Account", &generate_all_accounts());

        // custom_ui.rs types
        write_json_array("TimestampType", &generate_all_timestamp_types());
        write_json_array("CustomUI", &generate_all_custom_uis());
        write_json_array("SubscriptionSource", &generate_all_subscription_sources());
        write_json_array("Subscription", &generate_all_subscriptions());

        // extension.rs types
        write_json_array("SourceOpenType", &generate_all_source_open_types());
        write_json_array("ExtensionType", &generate_all_extension_types());
        write_json_array("ExtensionData", &generate_all_extension_data());

        // extension_manager.rs types
        write_json_array(
            "ExtensionManagerData",
            &generate_all_extension_manager_data(),
        );

        // extension_repo.rs types
        write_json_array("RemoteExtension", &generate_all_remote_extensions());
        write_json_array(
            "RemoteExtensionResult",
            &generate_all_remote_extension_results(),
        );
        write_json_array("ExtensionRepo", &generate_all_extension_repos());
        write_json_array("ExtensionKind", &generate_all_extension_kinds());

        // library.rs types
        write_json_array("TrackStatus", &generate_all_track_statuses());
        write_json_array("LibraryEntry", &generate_all_library_entries());
        write_json_array("EntryImport", &generate_all_entry_imports());
        write_json_array("ImportResult", &generate_all_import_results());

        // permission.rs types
        write_json_array("Permission", &generate_all_permissions());

        // settings.rs types
        write_json_array("SettingKind", &generate_all_setting_kinds());
        write_json_array("SettingValue", &generate_all_setting_values());
        write_json_array("DropdownOption", &generate_all_dropdown_options());
        write_json_array("SettingsUI", &generate_all_settings_uis());
        write_json_array("Setting", &generate_all_settings());

        // source.rs types
        write_json_array("MediaType", &generate_all_media_types());
        write_json_array("Link", &generate_all_links());
        write_json_array("EntryId", &generate_all_entry_ids());
        write_json_array("Entry", &generate_all_entries());
        write_json_array("EntryList", &generate_all_entry_lists());
        write_json_array("EntryListResult", &generate_all_entry_list_results());
        write_json_array("EpisodeId", &generate_all_episode_ids());
        write_json_array("Episode", &generate_all_episodes());
        write_json_array("ReleaseStatus", &generate_all_release_statuses());
        write_json_array("SourceType", &generate_all_source_types());
        write_json_array("EntryDetailed", &generate_all_entry_detailed());
        write_json_array(
            "EntryDetailedResult",
            &generate_all_entry_detailed_results(),
        );
        write_json_array("Source", &generate_all_sources());
        write_json_array("SourceResult", &generate_all_source_results());
        write_json_array("Paragraph", &generate_all_paragraphs());
        write_json_array("StreamSource", &generate_all_stream_sources());
        write_json_array("Subtitles", &generate_all_subtitles());
        write_json_array("ImageListAudio", &generate_all_image_list_audios());
    }

    fn write_json_array<T: serde::Serialize>(name: &str, data: &[T]) {
        let json = to_string_pretty(data).unwrap();
        fs::write(format!("{}/{}.json", PATH, name), json).unwrap();
    }
}
