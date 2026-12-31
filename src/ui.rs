use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSIndexSet, NSRange, NSSize, NSString, ns_string,
};

use crate::{
    app::ChooserContent,
    browsers::{Browser, ProfileNotice, Rule, rule_target_label},
    delegate::Delegate,
};

const WINDOW_PADDING: f64 = 24.0;
const CHOOSER_WIDTH: f64 = 480.0;
const CHOOSER_VISIBLE_ROWS: usize = 5;

pub fn browser_drag_type() -> &'static NSString {
    ns_string!("io.github.miguelcaravantes.choobro.browser-order")
}

pub struct Chooser {
    pub window: Retained<NSWindow>,
    pub table: Retained<NSTableView>,
    root: Retained<NSStackView>,
    list_height: Retained<NSLayoutConstraint>,
    pub preview: Retained<NSTextField>,
    pub copy: Retained<NSButton>,
    pub remember: Retained<NSButton>,
    profile_notice: Retained<NSTextField>,
    pub profile_details: Retained<NSButton>,
    settings: Retained<NSButton>,
    pub message: Retained<NSTextField>,
    pub open: Retained<NSButton>,
    pub cancel: Retained<NSButton>,
}

pub struct Settings {
    pub window: Retained<NSWindow>,
    pub heading: Retained<NSTextField>,
    pub refresh: Retained<NSButton>,
    pub tabs: Retained<NSSegmentedControl>,
    pub browsers_pane: Retained<NSStackView>,
    pub rules_pane: Retained<NSStackView>,
    pub profiles_pane: Retained<NSStackView>,
    pub profile_actions: [Retained<NSButton>; 3],
    profile_status: Retained<NSTextField>,
    pub status: Retained<NSTextField>,
    pub default_warning: Retained<NSTextField>,
    pub make_default: Retained<NSButton>,
    pub table: Retained<NSTableView>,
    pub sort: Retained<NSPopUpButton>,
    pub move_up: Retained<NSButton>,
    pub move_down: Retained<NSButton>,
    hint: Retained<NSTextField>,
    pub profiles: Retained<NSButton>,
    pub auto_open: Retained<NSButton>,
    pub timeout_seconds: Retained<NSTextField>,
    pub timeout_browser: Retained<NSPopUpButton>,
    pub timeout_details: Retained<NSStackView>,
    pub timeout_error: Retained<NSTextField>,
    pub rules_table: Retained<NSTableView>,
    pub rules_hint: Retained<NSTextField>,
    pub rule_domain: Retained<NSTextField>,
    pub rule_browser: Retained<NSPopUpButton>,
    pub remove_rule: Retained<NSButton>,
    pub rule_error: Retained<NSTextField>,
}

impl Chooser {
    pub fn copy_link(&self, pasteboard: &NSPasteboard, url: &NSString) {
        pasteboard.clearContents();
        let copied = pasteboard.setString_forType(url, ns_string!("public.utf8-plain-text"));
        self.message.setStringValue(if copied {
            ns_string!("Link copied.")
        } else {
            ns_string!("Could not copy the link. Try again.")
        });
    }

    pub fn dispatch_failed(&self, browser: &str, mtm: MainThreadMarker) {
        self.message.setStringValue(&NSString::from_str(&format!(
            "Could not open {browser}. Choose another browser or try again."
        )));
        present(&self.window, mtm);
    }

    pub fn update(
        &self,
        content: Option<&ChooserContent>,
        browser_count: usize,
        show: bool,
        reset_remember: bool,
        mtm: MainThreadMarker,
    ) {
        let notice = content.and_then(|content| content.profile_notice.as_ref());
        self.profile_notice
            .setHidden(!matches!(notice, Some(ProfileNotice::NoProfiles)));
        let denied = matches!(notice, Some(ProfileNotice::PermissionDenied(_)));
        self.profile_details.setHidden(!denied);
        self.settings.setHidden(denied);
        let Some(content) = content else {
            self.window.orderOut(None);
            self.preview.setStringValue(ns_string!(""));
            self.preview.setToolTip(None);
            self.remember.setState(NSControlStateValueOff);
            self.remember.setHidden(true);
            return;
        };
        self.preview.setStringValue(&content.preview);
        self.preview.setToolTip(Some(&content.preview));
        if reset_remember {
            self.remember.setState(NSControlStateValueOff);
        }
        if let Some(domain) = &content.domain {
            let label = format!("Always use this choice for {domain}");
            self.remember.setTitle(&NSString::from_str(&label));
            self.remember.setToolTip(Some(&NSString::from_str(&label)));
            self.remember.setHidden(false);
        } else {
            self.remember.setState(NSControlStateValueOff);
            self.remember.setHidden(true);
        }
        self.table.reloadData();
        let list_height = if browser_count == 0 {
            self.table.rowHeight()
        } else {
            let last_visible_row = self
                .table
                .rectOfRow(browser_count.min(CHOOSER_VISIBLE_ROWS) as isize - 1);
            last_visible_row.origin.y + last_visible_row.size.height
        };
        self.list_height.setConstant(list_height);
        self.window.setContentSize(NSSize::new(
            CHOOSER_WIDTH,
            self.root.fittingSize().height + 2.0 * WINDOW_PADDING,
        ));
        self.root.layoutSubtreeIfNeeded();
        if browser_count > 0 {
            self.table.selectRowIndexes_byExtendingSelection(
                &NSIndexSet::indexSetWithIndex(content.selected_row),
                false,
            );
            self.table.scrollRowToVisible(content.selected_row as isize);
        }
        self.message
            .setStringValue(&NSString::from_str(&if browser_count == 0 {
                "No enabled browsers. Open Settings to enable or refresh browsers.".into()
            } else if content.count > 1 {
                format!("Open all {} items in the selected browser.", content.count)
            } else {
                "Use ↑ ↓ to choose, Return to open, or Escape to cancel.".into()
            }));
        self.set_busy(false, browser_count);
        if show {
            present(&self.window, mtm);
            self.window.makeFirstResponder(Some(&self.table));
        }
    }

    pub fn set_busy(&self, busy: bool, browser_count: usize) {
        self.copy.setEnabled(!busy);
        self.remember.setEnabled(!busy && browser_count > 0);
        self.open.setEnabled(!busy && browser_count > 0);
        self.cancel.setEnabled(!busy);
        self.table.setEnabled(!busy);
        if busy {
            self.window.orderOut(None);
            self.message
                .setStringValue(ns_string!("Opening in your browser…"));
        }
    }
}

impl Settings {
    pub fn select_tab(&self, index: isize) {
        self.tabs.setSelectedSegment(index);
        self.heading.setStringValue(match index {
            1 => ns_string!("Domain Rules"),
            2 => ns_string!("Browser Profiles"),
            _ => ns_string!("Browsers"),
        });
        self.refresh.setHidden(index != 0);
        self.browsers_pane.setHidden(index != 0);
        self.rules_pane.setHidden(index != 1);
        self.profiles_pane.setHidden(index != 2);
    }

    pub fn update_profile_setup(
        &self,
        enabled: bool,
        notice: Option<&ProfileNotice>,
        chrome_beta_installed: bool,
    ) {
        self.profile_actions[2].setHidden(!chrome_beta_installed);
        self.profiles.setState(if enabled {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        for action in &self.profile_actions {
            action.setEnabled(enabled);
        }
        let status = match notice {
            Some(ProfileNotice::PermissionDenied(channels)) => {
                format!(
                    "macOS blocked access to {} profiles.",
                    channels.join(" and ")
                )
            }
            Some(ProfileNotice::NoProfiles) => "No Chrome profiles found.".into(),
            None => String::new(),
        };
        self.profile_status
            .setStringValue(&NSString::from_str(&status));
        self.profile_status.setHidden(status.is_empty());
    }

    pub fn update(&self, selected_row: usize, manual: bool) {
        self.sort.selectItemAtIndex(isize::from(manual));
        reload_table(&self.table);
        if self.table.numberOfRows() > 0 {
            self.table.selectRowIndexes_byExtendingSelection(
                &NSIndexSet::indexSetWithIndex(selected_row),
                false,
            );
            self.table.scrollRowToVisible(selected_row as isize);
        }
        self.hint.setStringValue(if self.table.numberOfRows() == 0 {
            ns_string!("No browsers found. Install a browser, then click Refresh.")
        } else if manual {
            ns_string!("Drag browsers or use the arrows to change their order.")
        } else {
            ns_string!("")
        });
        self.hint
            .setHidden(!manual && self.table.numberOfRows() > 0);
        self.update_move_buttons();
    }

    pub fn update_rules(&self, browsers: &[Browser], selected_row: Option<usize>) {
        reload_table(&self.rules_table);
        let count = self.rules_table.numberOfRows();
        if count > 0 {
            let row = selected_row
                .map(|r| (r as isize).min(count - 1))
                .unwrap_or(0)
                .max(0);
            self.rules_table.selectRowIndexes_byExtendingSelection(
                &NSIndexSet::indexSetWithIndex(row as usize),
                false,
            );
            self.rules_table.scrollRowToVisible(row);
        }
        self.rules_hint.setHidden(count > 0);
        self.update_rule_buttons();
        let previous = self
            .rule_browser
            .selectedItem()
            .and_then(|item| item.representedObject())
            .and_then(|object| object.downcast::<NSString>().ok())
            .map(|id| id.to_string())
            .unwrap_or_default();
        populate_browser_popup(
            &self.rule_browser,
            browsers,
            &previous,
            "Browser or profile…",
            false,
        );
    }

    pub fn update_rule_buttons(&self) {
        let row = self.rules_table.selectedRow();
        self.remove_rule
            .setEnabled(row >= 0 && row < self.rules_table.numberOfRows());
    }

    pub fn update_timeout(&self, browsers: &[Browser]) {
        let preference = crate::browsers::AutoOpen::load();
        self.timeout_error.setHidden(true);
        self.auto_open.setState(if preference.enabled {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        self.timeout_seconds
            .setStringValue(&NSString::from_str(&preference.seconds.to_string()));
        populate_browser_popup(
            &self.timeout_browser,
            browsers,
            &preference.browser_id,
            "Choose a browser…",
            true,
        );
        self.timeout_details.setHidden(!preference.enabled);
    }

    pub fn update_move_buttons(&self) {
        let row = self.table.selectedRow();
        let manual = self.sort.indexOfSelectedItem() == 1;
        self.move_up.setEnabled(manual && row > 0);
        self.move_down
            .setEnabled(manual && row >= 0 && row + 1 < self.table.numberOfRows());
    }

    pub fn set_status(&self, configuring: bool, status: &str) {
        self.make_default.setEnabled(!configuring);
        self.status.setStringValue(&NSString::from_str(status));
        self.default_warning
            .setHidden(crate::browsers::is_default_browser());
    }
}

pub fn confirm_quit(mtm: MainThreadMarker) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(ns_string!("Quit with pending requests?"));
    alert.setInformativeText(ns_string!(
        "Pending links and files are kept only in memory and will be discarded."
    ));
    alert.addButtonWithTitle(ns_string!("Keep ChooBro Open"));
    alert.addButtonWithTitle(ns_string!("Quit"));
    alert.runModal() == NSAlertSecondButtonReturn
}

pub fn label(text: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    NSTextField::labelWithString(&NSString::from_str(text), mtm)
}

fn populate_browser_popup(
    popup: &NSPopUpButton,
    browsers: &[Browser],
    preferred_key: &str,
    placeholder: &str,
    show_unavailable: bool,
) {
    popup.removeAllItems();
    popup.addItemWithTitle(&NSString::from_str(placeholder));
    let excluded = crate::browsers::exclusions();
    let mut selected = 0;
    let mut listed = std::collections::BTreeSet::new();
    let mut titles = std::collections::BTreeSet::from([placeholder.to_lowercase()]);
    if show_unavailable {
        titles.insert("saved browser unavailable".into());
    }
    for browser in browsers
        .iter()
        .filter(|browser| browser.is_visible(&excluded))
    {
        let key = browser.target_key();
        if !listed.insert(key.clone()) {
            continue;
        }
        let base = if browsers
            .iter()
            .any(|other| other.name == browser.name && other.id != browser.id)
        {
            format!("{} ({})", browser.name, browser.id)
        } else {
            browser.name.clone()
        };
        let mut title = base.clone();
        let mut suffix = 2;
        while !titles.insert(title.to_lowercase()) {
            title = format!("{base} ({suffix})");
            suffix += 1;
        }
        popup.addItemWithTitle(&NSString::from_str(&title));
        let index = popup.numberOfItems() - 1;
        if let Some(item) = popup.itemAtIndex(index) {
            unsafe {
                item.setRepresentedObject(Some(&NSString::from_str(&key)));
            }
            let tooltip = browser.profile.as_ref().map_or_else(
                || browser.path.clone(),
                |directory| format!("{}\nProfile folder: {directory}", browser.path),
            );
            item.setToolTip(Some(&NSString::from_str(&tooltip)));
        }
        if key == preferred_key {
            selected = index;
        }
    }
    if show_unavailable && selected == 0 && !preferred_key.is_empty() {
        popup
            .itemAtIndex(0)
            .unwrap()
            .setTitle(ns_string!("Saved browser unavailable"));
    }
    popup.selectItemAtIndex(selected);
}

fn reload_table(table: &NSTableView) {
    table.noteNumberOfRowsChanged();
    table.reloadDataForRowIndexes_columnIndexes(
        &NSIndexSet::indexSetWithIndexesInRange(NSRange::new(0, table.numberOfRows() as usize)),
        &NSIndexSet::indexSetWithIndexesInRange(NSRange::new(0, table.numberOfColumns() as usize)),
    );
}

fn stack(mtm: MainThreadMarker, vertical: bool) -> Retained<NSStackView> {
    let stack = NSStackView::new(mtm);
    stack.setOrientation(if vertical {
        NSUserInterfaceLayoutOrientation::Vertical
    } else {
        NSUserInterfaceLayoutOrientation::Horizontal
    });
    stack.setAlignment(if vertical {
        NSLayoutAttribute::Leading
    } else {
        NSLayoutAttribute::CenterY
    });
    stack.setSpacing(12.0);
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    stack
}

enum ButtonAction {
    CopyLink,
    Settings,
    Cancel,
    Open,
    MakeDefault,
    ProfilePrivacy,
    ShowProfileSettings,
    ChooseChromeFolder,
    ChooseChromeBetaFolder,
    MoveUp,
    MoveDown,
    AddRule,
    RemoveRule,
}

impl ButtonAction {
    fn selector(&self) -> Sel {
        match self {
            Self::CopyLink => sel!(copyLink:),
            Self::Settings => sel!(showSettings:),
            Self::Cancel => sel!(cancelRequest:),
            Self::Open => sel!(openBrowser:),
            Self::MakeDefault => sel!(makeDefault:),
            Self::ProfilePrivacy => sel!(openProfilePrivacy:),
            Self::ShowProfileSettings => sel!(showProfileSettings:),
            Self::ChooseChromeFolder => sel!(chooseChromeFolder:),
            Self::ChooseChromeBetaFolder => sel!(chooseChromeBetaFolder:),
            Self::MoveUp => sel!(moveBrowserUp:),
            Self::MoveDown => sel!(moveBrowserDown:),
            Self::AddRule => sel!(addRule:),
            Self::RemoveRule => sel!(removeRule:),
        }
    }
}

fn button(title: &str, action: ButtonAction, target: &Delegate) -> Retained<NSButton> {
    unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(action.selector()),
            target.mtm(),
        )
    }
}

fn window(
    title: &str,
    width: f64,
    height: f64,
    content: &NSView,
    style: NSWindowStyleMask,
    target: &Delegate,
) -> (Retained<NSWindow>, Retained<NSStackView>) {
    let mtm = target.mtm();
    let controller = NSViewController::new(mtm);
    controller.setView(content);
    let window = NSWindow::windowWithContentViewController(&controller);
    window.setStyleMask(style);
    window.setContentSize(NSSize::new(width, height));
    window.setTitle(&NSString::from_str(title));
    window.setDelegate(Some(ProtocolObject::from_ref(target)));
    window.center();
    content.setWantsLayer(true);
    let root = stack(mtm, true);
    content.addSubview(&root);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        root.widthAnchor()
            .constraintEqualToConstant(width - 2.0 * WINDOW_PADDING),
        root.leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), WINDOW_PADDING),
        root.trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -WINDOW_PADDING),
        root.topAnchor()
            .constraintEqualToAnchor_constant(&content.topAnchor(), WINDOW_PADDING),
        root.bottomAnchor()
            .constraintEqualToAnchor_constant(&content.bottomAnchor(), -WINDOW_PADDING),
    ]));
    (window, root)
}

fn fill_width(view: &NSView, root: &NSView) {
    view.widthAnchor()
        .constraintEqualToAnchor(&root.widthAnchor())
        .setActive(true);
}

pub fn chooser(target: &Delegate) -> Chooser {
    let mtm = target.mtm();
    let backdrop = NSVisualEffectView::new(mtm);
    backdrop.setMaterial(NSVisualEffectMaterial::Popover);
    backdrop.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    let (window, root) = window(
        "Choose Browser",
        CHOOSER_WIDTH,
        400.0,
        &backdrop,
        NSWindowStyleMask::Titled | NSWindowStyleMask::FullSizeContentView,
        target,
    );
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTitlebarAppearsTransparent(true);
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    let heading = label("Open with…", mtm);
    heading.setFont(Some(&NSFont::boldSystemFontOfSize(20.0)));
    let header = stack(mtm, false);
    header.addArrangedSubview(&heading);
    header.addArrangedSubview(&NSView::new(mtm));
    let copy = button("Copy Link", ButtonAction::CopyLink, target);
    copy.setToolTip(Some(ns_string!("Copy the full displayed link")));
    copy.setKeyEquivalent(ns_string!("c"));
    copy.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
    header.addArrangedSubview(&copy);
    root.addArrangedSubview(&header);
    fill_width(&header, &root);
    let preview = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
    preview.setSelectable(false);
    preview.setPreferredMaxLayoutWidth(432.0);
    preview.setLineBreakMode(NSLineBreakMode::ByCharWrapping);
    preview.setMaximumNumberOfLines(3);
    preview
        .cell()
        .expect("URL preview cell")
        .setTruncatesLastVisibleLine(true);
    root.addArrangedSubview(&preview);
    fill_width(&preview, &root);

    let table = NSTableView::new(mtm);
    let column =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("browser"));
    column.setWidth(420.0);
    table.addTableColumn(&column);
    table.setHeaderView(None);
    table.setRowHeight(44.0);
    table.setAllowsEmptySelection(false);
    table.setAllowsMultipleSelection(false);
    unsafe {
        table.setDataSource(Some(ProtocolObject::from_ref(target)));
        table.setDelegate(Some(ProtocolObject::from_ref(target)));
        table.setTarget(Some(target));
        table.setDoubleAction(Some(sel!(openBrowser:)));
    }
    table.setAccessibilityLabel(Some(ns_string!("Browser choices")));
    table.setBackgroundColor(&NSColor::clearColor());
    let scroll = NSScrollView::new(mtm);
    scroll.setDrawsBackground(false);
    scroll.setVerticalScrollElasticity(NSScrollElasticity::None);
    scroll.setDocumentView(Some(&table));
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    root.addArrangedSubview(&scroll);
    fill_width(&scroll, &root);
    let list_height = scroll
        .heightAnchor()
        .constraintEqualToConstant(table.rowHeight());
    list_height.setActive(true);

    let remember = unsafe {
        NSButton::checkboxWithTitle_target_action(
            ns_string!("Always use this choice for this domain"),
            Some(target),
            Some(sel!(toggleRemember:)),
            mtm,
        )
    };
    remember.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    remember.setHidden(true);
    root.addArrangedSubview(&remember);
    fill_width(&remember, &root);

    let profile_notice = label("No Chrome profiles found.", mtm);
    profile_notice.setTextColor(Some(&NSColor::secondaryLabelColor()));
    profile_notice.setHidden(true);
    root.addArrangedSubview(&profile_notice);
    let profile_details = button(
        "Profile Access Denied…",
        ButtonAction::ShowProfileSettings,
        target,
    );
    profile_details.setToolTip(Some(ns_string!(
        "Open Profile Settings to view access details."
    )));
    profile_details.setHidden(true);

    let message = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
    message.setSelectable(false);
    message.setPreferredMaxLayoutWidth(432.0);
    message.setMaximumNumberOfLines(2);
    message.setTextColor(Some(&NSColor::secondaryLabelColor()));
    root.addArrangedSubview(&message);
    fill_width(&message, &root);
    message
        .heightAnchor()
        .constraintEqualToConstant(36.0)
        .setActive(true);
    let actions = stack(mtm, false);
    let settings = button("Settings…", ButtonAction::Settings, target);
    let cancel = button("Cancel", ButtonAction::Cancel, target);
    cancel.setKeyEquivalent(ns_string!("\u{1b}"));
    let open = button("Open", ButtonAction::Open, target);
    open.setKeyEquivalent(ns_string!("\r"));
    actions.addArrangedSubview(&settings);
    actions.addArrangedSubview(&profile_details);
    let spacer = NSView::new(mtm);
    actions.addArrangedSubview(&spacer);
    actions.addArrangedSubview(&cancel);
    actions.addArrangedSubview(&open);
    root.addArrangedSubview(&actions);
    fill_width(&actions, &root);
    window.setInitialFirstResponder(Some(&table));
    Chooser {
        window,
        table,
        root,
        list_height,
        preview,
        copy,
        remember,
        profile_notice,
        profile_details,
        settings,
        message,
        open,
        cancel,
    }
}

pub fn browser_cell(
    browser: &Browser,
    table: &NSTableView,
    icon_inset: f64,
    show_path: bool,
) -> Retained<NSView> {
    let cell = unsafe { table.makeViewWithIdentifier_owner(ns_string!("browser"), None) }
        .and_then(|view| view.downcast::<NSTableCellView>().ok())
        .unwrap_or_else(|| {
            let mtm = table.mtm();
            let cell = NSTableCellView::new(mtm);
            cell.setIdentifier(Some(ns_string!("browser")));
            let icon = NSImageView::new(mtm);
            icon.setTranslatesAutoresizingMaskIntoConstraints(false);
            let text = label("", mtm);
            text.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
            text.setTranslatesAutoresizingMaskIntoConstraints(false);
            cell.addSubview(&icon);
            cell.addSubview(&text);
            unsafe {
                cell.setTextField(Some(&text));
                cell.setImageView(Some(&icon));
            }
            NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
                icon.leadingAnchor()
                    .constraintEqualToAnchor_constant(&cell.leadingAnchor(), icon_inset),
                icon.centerYAnchor()
                    .constraintEqualToAnchor(&cell.centerYAnchor()),
                icon.widthAnchor().constraintEqualToConstant(28.0),
                icon.heightAnchor().constraintEqualToConstant(28.0),
                text.leadingAnchor()
                    .constraintEqualToAnchor_constant(&icon.trailingAnchor(), 12.0),
                text.trailingAnchor()
                    .constraintEqualToAnchor_constant(&cell.trailingAnchor(), -8.0),
                text.centerYAnchor()
                    .constraintEqualToAnchor(&cell.centerYAnchor()),
            ]));
            cell
        });
    let title = if show_path {
        format!("{} — {}", browser.name, browser.path)
    } else {
        browser.name.clone()
    };
    unsafe { cell.textField() }
        .expect("browser cell text subview")
        .setStringValue(&NSString::from_str(&title));
    unsafe { cell.imageView() }
        .expect("browser cell image subview")
        .setImage(Some(&browser.icon));
    cell.setToolTip(Some(&NSString::from_str(&browser.path)));
    Retained::into_super(cell)
}

pub fn browser_toggle(
    browser: &Browser,
    index: usize,
    enabled: bool,
    parent_visible: bool,
    table: &NSTableView,
    target: &Delegate,
) -> Retained<NSView> {
    let cell = unsafe { table.makeViewWithIdentifier_owner(ns_string!("enabled"), None) }
        .and_then(|view| view.downcast::<NSTableCellView>().ok())
        .unwrap_or_else(|| {
            let mtm = target.mtm();
            let cell = NSTableCellView::new(mtm);
            cell.setIdentifier(Some(ns_string!("enabled")));
            let toggle = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    ns_string!(""),
                    Some(target),
                    Some(sel!(toggleBrowser:)),
                    mtm,
                )
            };
            toggle.setTranslatesAutoresizingMaskIntoConstraints(false);
            cell.addSubview(&toggle);
            NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
                toggle
                    .centerXAnchor()
                    .constraintEqualToAnchor(&cell.centerXAnchor()),
                toggle
                    .centerYAnchor()
                    .constraintEqualToAnchor(&cell.centerYAnchor()),
            ]));
            cell
        });
    let toggle = cell
        .subviews()
        .objectAtIndex(0)
        .downcast::<NSButton>()
        .expect("browser toggle subview");
    toggle.setTag(index as isize);
    toggle.setState(if enabled {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    toggle.setEnabled(parent_visible);
    let description = NSString::from_str(&if parent_visible {
        format!("Show {} in the browser chooser", browser.name)
    } else {
        format!("{} is hidden because its browser is hidden", browser.name)
    });
    toggle.setAccessibilityLabel(Some(&description));
    toggle.setToolTip(Some(&description));
    Retained::into_super(cell)
}

pub fn rule_domain_cell(pattern: &str, table: &NSTableView) -> Retained<NSView> {
    let cell = unsafe { table.makeViewWithIdentifier_owner(ns_string!("ruleDomain"), None) }
        .and_then(|view| view.downcast::<NSTableCellView>().ok())
        .unwrap_or_else(|| {
            let mtm = table.mtm();
            let cell = NSTableCellView::new(mtm);
            cell.setIdentifier(Some(ns_string!("ruleDomain")));
            let text = label("", mtm);
            text.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
            text.setTranslatesAutoresizingMaskIntoConstraints(false);
            cell.addSubview(&text);
            unsafe {
                cell.setTextField(Some(&text));
            }
            NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
                text.leadingAnchor()
                    .constraintEqualToAnchor_constant(&cell.leadingAnchor(), 8.0),
                text.trailingAnchor()
                    .constraintEqualToAnchor_constant(&cell.trailingAnchor(), -8.0),
                text.centerYAnchor()
                    .constraintEqualToAnchor(&cell.centerYAnchor()),
            ]));
            cell
        });
    let value = NSString::from_str(pattern);
    unsafe { cell.textField() }
        .expect("rule domain cell text subview")
        .setStringValue(&value);
    cell.setToolTip(Some(&value));
    Retained::into_super(cell)
}

pub fn rule_browser_cell(
    rule: &Rule,
    browsers: &[Browser],
    table: &NSTableView,
    target: &Delegate,
) -> Retained<NSView> {
    let cell = unsafe { table.makeViewWithIdentifier_owner(ns_string!("ruleTarget"), None) }
        .unwrap_or_else(|| {
            let mtm = table.mtm();
            let cell = NSView::new(mtm);
            cell.setIdentifier(Some(ns_string!("ruleTarget")));
            let popup = NSPopUpButton::new(mtm);
            popup.setAutoenablesItems(false);
            unsafe {
                popup.setTarget(Some(target));
                popup.setAction(Some(sel!(changeRuleTarget:)));
            }
            popup.setTranslatesAutoresizingMaskIntoConstraints(false);
            cell.addSubview(&popup);
            NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
                popup
                    .leadingAnchor()
                    .constraintEqualToAnchor_constant(&cell.leadingAnchor(), 4.0),
                popup
                    .trailingAnchor()
                    .constraintEqualToAnchor_constant(&cell.trailingAnchor(), -8.0),
                popup
                    .centerYAnchor()
                    .constraintEqualToAnchor(&cell.centerYAnchor()),
            ]));
            cell
        });
    let popup = cell
        .subviews()
        .objectAtIndex(0)
        .downcast::<NSPopUpButton>()
        .expect("rule target popup");
    let status = browsers
        .iter()
        .find(|browser| browser.target_key() == rule.target_key)
        .map_or_else(
            || format!("Unavailable ({})", rule_target_label(&rule.target_key)),
            |browser| format!("{} (hidden)", browser.name),
        );
    populate_browser_popup(&popup, browsers, &rule.target_key, &status, false);
    if popup.indexOfSelectedItem() == 0 {
        popup.itemAtIndex(0).unwrap().setEnabled(false);
        popup.setEnabled(popup.numberOfItems() > 1);
    } else {
        popup.removeItemAtIndex(0);
        popup.setEnabled(true);
    }
    popup.setAccessibilityLabel(Some(&NSString::from_str(&format!(
        "Browser or profile for {}",
        rule.pattern
    ))));
    cell
}

pub fn settings(target: &Delegate, configuring: bool) -> Settings {
    let mtm = target.mtm();
    let (window, root) = window(
        "ChooBro Settings",
        560.0,
        620.0,
        &NSView::new(mtm),
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
        target,
    );
    let heading = label("Browsers", mtm);
    heading.setFont(Some(&NSFont::boldSystemFontOfSize(20.0)));
    let refresh = button("", ButtonAction::Settings, target);
    let tabs = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &NSArray::from_slice(&[
                ns_string!("Browsers"),
                ns_string!("Rules"),
                ns_string!("Profiles"),
            ]),
            NSSegmentSwitchTracking::SelectOne,
            Some(target),
            Some(sel!(changeSettingsTab:)),
            mtm,
        )
    };
    tabs.setSelectedSegment(0);
    tabs.setAccessibilityLabel(Some(ns_string!("Settings sections")));
    let header = stack(mtm, false);
    header.setSpacing(8.0);
    header.addArrangedSubview(&heading);
    header.addArrangedSubview(&refresh);
    header.addArrangedSubview(&NSView::new(mtm));
    header.addArrangedSubview(&tabs);
    root.addArrangedSubview(&header);
    fill_width(&header, &root);

    let browsers_pane = stack(mtm, true);
    let subtitle = label("Show in browser chooser:", mtm);
    subtitle.setTextColor(Some(&NSColor::secondaryLabelColor()));
    let toolbar = stack(mtm, false);
    toolbar.addArrangedSubview(&subtitle);
    toolbar.addArrangedSubview(&NSView::new(mtm));
    toolbar.addArrangedSubview(&label("Sort:", mtm));
    let sort = NSPopUpButton::new(mtm);
    sort.addItemsWithTitles(&NSArray::from_slice(&[
        ns_string!("Alphabetical"),
        ns_string!("Manual"),
    ]));
    sort.setAccessibilityLabel(Some(ns_string!("Browser sort order")));
    unsafe {
        sort.setTarget(Some(target));
        sort.setAction(Some(sel!(changeBrowserSort:)));
    }
    toolbar.addArrangedSubview(&sort);
    browsers_pane.addArrangedSubview(&toolbar);
    fill_width(&toolbar, &browsers_pane);

    let table = NSTableView::new(mtm);
    table.setIdentifier(Some(ns_string!("settingsBrowsers")));
    table.registerForDraggedTypes(&NSArray::from_slice(&[browser_drag_type()]));
    table.setDraggingSourceOperationMask_forLocal(NSDragOperation::Move, true);
    table.setDraggingSourceOperationMask_forLocal(NSDragOperation::None, false);
    let enabled =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("enabled"));
    enabled.setWidth(20.0);
    enabled.setMinWidth(20.0);
    enabled.setMaxWidth(20.0);
    let browser =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("browser"));
    browser.setWidth(400.0);
    table.addTableColumn(&enabled);
    table.addTableColumn(&browser);
    table.setHeaderView(None);
    table.setStyle(NSTableViewStyle::Inset);
    table.setRowHeight(44.0);
    table.setAllowsEmptySelection(false);
    table.setAllowsMultipleSelection(false);
    table.setColumnAutoresizingStyle(
        NSTableViewColumnAutoresizingStyle::LastColumnOnlyAutoresizingStyle,
    );
    table.setAccessibilityLabel(Some(ns_string!("Browsers shown in the chooser")));
    unsafe {
        table.setDataSource(Some(ProtocolObject::from_ref(target)));
        table.setDelegate(Some(ProtocolObject::from_ref(target)));
    }
    let scroll = NSScrollView::new(mtm);
    scroll.setDocumentView(Some(&table));
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setBorderType(NSBorderType::BezelBorder);
    let list_area = stack(mtm, false);
    list_area.setAlignment(NSLayoutAttribute::Top);
    list_area.addArrangedSubview(&scroll);
    let moves = stack(mtm, true);
    moves.setSpacing(6.0);
    let move_up = button("", ButtonAction::MoveUp, target);
    let move_down = button("", ButtonAction::MoveDown, target);
    for (control, symbol, description) in [
        (&move_up, "chevron.up", "Move selected browser up"),
        (&move_down, "chevron.down", "Move selected browser down"),
        (&refresh, "arrow.clockwise", "Refresh browsers"),
    ] {
        control.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&NSString::from_str(description)),
            )
            .as_deref(),
        );
        control.setImagePosition(NSCellImagePosition::ImageOnly);
        control.setAccessibilityLabel(Some(&NSString::from_str(description)));
        control.setToolTip(Some(&NSString::from_str(description)));
        control
            .widthAnchor()
            .constraintEqualToConstant(32.0)
            .setActive(true);
    }
    moves.addArrangedSubview(&move_up);
    moves.addArrangedSubview(&move_down);
    list_area.addArrangedSubview(&moves);
    browsers_pane.addArrangedSubview(&list_area);
    fill_width(&list_area, &browsers_pane);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        scroll
            .heightAnchor()
            .constraintEqualToAnchor(&list_area.heightAnchor()),
        scroll
            .heightAnchor()
            .constraintGreaterThanOrEqualToConstant(322.0),
    ]));
    let hint = label("", mtm);
    hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
    hint.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    browsers_pane.addArrangedSubview(&hint);
    fill_width(&hint, &browsers_pane);
    let auto_open = unsafe {
        NSButton::checkboxWithTitle_target_action(
            ns_string!("Automatically open a browser after waiting"),
            Some(target),
            Some(sel!(changeTimeout:)),
            mtm,
        )
    };
    browsers_pane.addArrangedSubview(&auto_open);
    let timeout_details = stack(mtm, true);
    timeout_details.setSpacing(6.0);
    let timeout_row = stack(mtm, false);
    timeout_row.addArrangedSubview(&label("After", mtm));
    let timeout_seconds = NSTextField::new(mtm);
    timeout_seconds.setAccessibilityLabel(Some(ns_string!("Auto-open delay in seconds")));
    timeout_seconds
        .widthAnchor()
        .constraintEqualToConstant(70.0)
        .setActive(true);
    let timeout_browser = NSPopUpButton::new(mtm);
    timeout_browser.setAccessibilityLabel(Some(ns_string!("Auto-open browser")));
    unsafe {
        timeout_seconds.setTarget(Some(target));
        timeout_seconds.setAction(Some(sel!(changeTimeout:)));
        timeout_seconds.setDelegate(Some(ProtocolObject::from_ref(target)));
        timeout_browser.setTarget(Some(target));
        timeout_browser.setAction(Some(sel!(changeTimeout:)));
    }
    timeout_row.addArrangedSubview(&timeout_seconds);
    timeout_row.addArrangedSubview(&label("seconds, open in", mtm));
    timeout_row.addArrangedSubview(&timeout_browser);
    timeout_details.addArrangedSubview(&timeout_row);
    let timeout_help = NSTextField::wrappingLabelWithString(
        ns_string!(
            "Optional. Keyboard or mouse interaction cancels automatic opening for that request. Only enabled browsers can be used."
        ),
        mtm,
    );
    timeout_help.setTextColor(Some(&NSColor::secondaryLabelColor()));
    timeout_help.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    let timeout_error = label("Enter a number of seconds greater than zero.", mtm);
    timeout_error.setTextColor(Some(&NSColor::systemRedColor()));
    timeout_error.setHidden(true);
    timeout_details.addArrangedSubview(&timeout_error);
    timeout_details.addArrangedSubview(&timeout_help);
    fill_width(&timeout_help, &timeout_details);
    browsers_pane.addArrangedSubview(&timeout_details);
    fill_width(&timeout_details, &browsers_pane);
    timeout_details.setHidden(true);
    root.addArrangedSubview(&browsers_pane);
    fill_width(&browsers_pane, &root);

    let rules_pane = stack(mtm, true);
    let rules_subtitle = NSTextField::wrappingLabelWithString(
        ns_string!(
            "Links matching a saved domain open directly in its assigned browser or profile."
        ),
        mtm,
    );
    rules_subtitle.setTextColor(Some(&NSColor::secondaryLabelColor()));
    rules_pane.addArrangedSubview(&rules_subtitle);
    fill_width(&rules_subtitle, &rules_pane);

    let add_row = stack(mtm, false);
    let rule_domain = NSTextField::new(mtm);
    rule_domain.setPlaceholderString(Some(ns_string!("example.com or *.example.com")));
    rule_domain.setAccessibilityLabel(Some(ns_string!("Domain")));
    unsafe {
        rule_domain.setTarget(Some(target));
        rule_domain.setAction(Some(sel!(addRule:)));
    }
    let rule_browser = NSPopUpButton::new(mtm);
    rule_browser.setAccessibilityLabel(Some(ns_string!("Browser or profile for domain")));
    let add_rule = button("Add Rule", ButtonAction::AddRule, target);
    add_row.addArrangedSubview(&rule_domain);
    add_row.addArrangedSubview(&rule_browser);
    add_row.addArrangedSubview(&add_rule);
    rules_pane.addArrangedSubview(&add_row);
    fill_width(&add_row, &rules_pane);
    rule_domain
        .widthAnchor()
        .constraintGreaterThanOrEqualToConstant(200.0)
        .setActive(true);
    rule_browser
        .widthAnchor()
        .constraintLessThanOrEqualToConstant(200.0)
        .setActive(true);

    let rule_error = label(
        "Enter a valid domain and choose a visible browser or profile.",
        mtm,
    );
    rule_error.setTextColor(Some(&NSColor::systemRedColor()));
    rule_error.setHidden(true);
    rules_pane.addArrangedSubview(&rule_error);
    fill_width(&rule_error, &rules_pane);

    let rules_table = NSTableView::new(mtm);
    rules_table.setIdentifier(Some(ns_string!("settingsRules")));
    let domain_col =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("ruleDomain"));
    domain_col.setTitle(ns_string!("Domain"));
    domain_col.setWidth(240.0);
    domain_col.setMinWidth(140.0);
    let browser_col =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(mtm), ns_string!("ruleBrowser"));
    browser_col.setTitle(ns_string!("Browser or profile"));
    browser_col.setWidth(216.0);
    browser_col.setMinWidth(140.0);
    rules_table.addTableColumn(&domain_col);
    rules_table.addTableColumn(&browser_col);
    rules_table.setHeaderView(None);
    rules_table.setStyle(NSTableViewStyle::Inset);
    rules_table.setRowHeight(40.0);
    rules_table.setAllowsEmptySelection(true);
    rules_table.setAllowsMultipleSelection(false);
    rules_table.setColumnAutoresizingStyle(
        NSTableViewColumnAutoresizingStyle::LastColumnOnlyAutoresizingStyle,
    );
    rules_table.setAccessibilityLabel(Some(ns_string!("Saved domain rules")));
    unsafe {
        rules_table.setDataSource(Some(ProtocolObject::from_ref(target)));
        rules_table.setDelegate(Some(ProtocolObject::from_ref(target)));
    }
    let rules_scroll = NSScrollView::new(mtm);
    rules_scroll.setDocumentView(Some(&rules_table));
    rules_scroll.setHasVerticalScroller(true);
    rules_scroll.setScrollerStyle(NSScrollerStyle::Legacy);
    rules_scroll.setAutohidesScrollers(true);
    rules_scroll.setBorderType(NSBorderType::BezelBorder);
    let rules_list_area = stack(mtm, false);
    rules_list_area.setAlignment(NSLayoutAttribute::Top);
    rules_list_area.addArrangedSubview(&rules_scroll);
    rules_pane.addArrangedSubview(&rules_list_area);
    fill_width(&rules_list_area, &rules_pane);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        rules_scroll
            .heightAnchor()
            .constraintEqualToAnchor(&rules_list_area.heightAnchor()),
        rules_scroll
            .heightAnchor()
            .constraintGreaterThanOrEqualToConstant(220.0),
    ]));

    let rules_footer = stack(mtm, false);
    let rules_hint = label(
        "No domain rules yet. Add one above or from the chooser.",
        mtm,
    );
    rules_hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
    rules_hint.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    let remove_rule = button("Remove Selected", ButtonAction::RemoveRule, target);
    remove_rule.setEnabled(false);
    rules_footer.addArrangedSubview(&rules_hint);
    rules_footer.addArrangedSubview(&NSView::new(mtm));
    rules_footer.addArrangedSubview(&remove_rule);
    rules_pane.addArrangedSubview(&rules_footer);
    fill_width(&rules_footer, &rules_pane);
    root.addArrangedSubview(&rules_pane);
    fill_width(&rules_pane, &root);

    let profiles_pane = stack(mtm, true);
    let profiles = unsafe {
        NSButton::checkboxWithTitle_target_action(
            ns_string!("Show Chrome profiles in the chooser"),
            Some(target),
            Some(sel!(toggleBrowserProfiles:)),
            mtm,
        )
    };
    profiles_pane.addArrangedSubview(&profiles);
    for text in [
        "Profile support is currently limited to Google Chrome, including Chrome Beta.",
        "ChooBro needs access to each Chrome version’s data folder to find its profiles. Other local apps may be able to see links opened in a profile.",
        "Use the Browsers tab to choose which profiles appear and in what order.",
    ] {
        let help = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
        help.setTextColor(Some(&NSColor::secondaryLabelColor()));
        profiles_pane.addArrangedSubview(&help);
        fill_width(&help, &profiles_pane);
    }
    let profile_actions = [
        button(
            "Open Files & Folders…",
            ButtonAction::ProfilePrivacy,
            target,
        ),
        button(
            "Choose Chrome Folder…",
            ButtonAction::ChooseChromeFolder,
            target,
        ),
        button(
            "Choose Chrome Beta Folder…",
            ButtonAction::ChooseChromeBetaFolder,
            target,
        ),
    ];
    profile_actions[2].setHidden(true);
    let profile_status = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
    profile_status.setTextColor(Some(&NSColor::secondaryLabelColor()));
    profile_status.setHidden(true);
    profiles_pane.addArrangedSubview(&profile_status);
    fill_width(&profile_status, &profiles_pane);
    for action in &profile_actions {
        action.setEnabled(false);
    }
    profiles_pane.addArrangedSubview(&profile_actions[0]);
    let permission_steps = NSTextField::wrappingLabelWithString(
        ns_string!(
            "1. In System Settings, find ChooBro and click the arrow next to it.\n2. Turn on the switch for your browser, such as Google Chrome.\n3. Return to ChooBro to refresh the profile list."
        ),
        mtm,
    );
    profiles_pane.addArrangedSubview(&permission_steps);
    fill_width(&permission_steps, &profiles_pane);
    let fallback = NSTextField::wrappingLabelWithString(
        ns_string!(
            "If ChooBro or your browser isn’t listed, or the switch turns itself off, use the matching folder button below."
        ),
        mtm,
    );
    fallback.setTextColor(Some(&NSColor::secondaryLabelColor()));
    profiles_pane.addArrangedSubview(&fallback);
    fill_width(&fallback, &profiles_pane);
    for action in &profile_actions[1..] {
        profiles_pane.addArrangedSubview(action);
    }
    root.addArrangedSubview(&profiles_pane);
    fill_width(&profiles_pane, &root);
    profiles_pane.setHidden(true);

    let divider = NSBox::new(mtm);
    divider.setBoxType(NSBoxType::Separator);
    root.addArrangedSubview(&divider);
    fill_width(&divider, &root);
    divider
        .heightAnchor()
        .constraintEqualToConstant(1.0)
        .setActive(true);
    let default_section = stack(mtm, true);
    default_section.setSpacing(8.0);
    let default_header = stack(mtm, false);
    let default_heading = label("Default browser", mtm);
    default_heading.setFont(Some(&NSFont::boldSystemFontOfSize(15.0)));
    default_header.addArrangedSubview(&default_heading);
    default_header.addArrangedSubview(&NSView::new(mtm));
    let make_default = button("Make Default Browser…", ButtonAction::MakeDefault, target);
    make_default.setEnabled(!configuring);
    default_header.addArrangedSubview(&make_default);
    default_section.addArrangedSubview(&default_header);
    fill_width(&default_header, &default_section);
    let default_warning = NSTextField::wrappingLabelWithString(
        ns_string!("ChooBro must be your default browser to choose where links open."),
        mtm,
    );
    default_warning.setTextColor(Some(&NSColor::systemRedColor()));
    default_warning.setHidden(crate::browsers::is_default_browser());
    default_section.addArrangedSubview(&default_warning);
    fill_width(&default_warning, &default_section);
    let status = label(&crate::browsers::default_status(), mtm);
    status.setMaximumNumberOfLines(3);
    default_section.addArrangedSubview(&status);
    fill_width(&status, &default_section);
    let help = label(
        "You can also change the default browser in System Settings.",
        mtm,
    );
    help.setTextColor(Some(&NSColor::secondaryLabelColor()));
    help.setFont(Some(&NSFont::systemFontOfSize(
        NSFont::smallSystemFontSize(),
    )));
    default_section.addArrangedSubview(&help);
    root.addArrangedSubview(&default_section);
    fill_width(&default_section, &root);
    Settings {
        window,
        heading,
        refresh,
        tabs,
        browsers_pane,
        rules_pane,
        profiles_pane,
        profile_actions,
        profile_status,
        status,
        default_warning,
        make_default,
        table,
        sort,
        move_up,
        move_down,
        hint,
        profiles,
        auto_open,
        timeout_seconds,
        timeout_browser,
        timeout_details,
        timeout_error,
        rules_table,
        rules_hint,
        rule_domain,
        rule_browser,
        remove_rule,
        rule_error,
    }
}

fn menu(target: &Delegate) -> Retained<NSMenu> {
    let menu = NSMenu::new(target.mtm());
    for (title, action, key) in [
        ("Settings…", sel!(showSettings:), ","),
        ("Show Pending Links", sel!(showChooser:), ""),
        ("Quit ChooBro", sel!(quit:), "q"),
    ] {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(target.mtm()),
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
    menu
}

pub fn menus(target: &Delegate) -> Retained<NSStatusItem> {
    let app = NSApplication::sharedApplication(target.mtm());
    let main = NSMenu::new(target.mtm());
    let item = NSMenuItem::new(target.mtm());
    item.setSubmenu(Some(&menu(target)));
    main.addItem(&item);
    app.setMainMenu(Some(&main));
    let status = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = status.button(target.mtm()) {
        button.setTitle(ns_string!("CB"));
        button.setToolTip(Some(ns_string!("ChooBro — Choose Browser")));
    }
    status.setMenu(Some(&menu(target)));
    status
}

pub fn alert(title: &str, detail: &str, mtm: MainThreadMarker) {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(detail));
    alert.addButtonWithTitle(ns_string!("OK"));
    alert.runModal();
}

pub fn present(window: &NSWindow, mtm: MainThreadMarker) {
    #[allow(deprecated)]
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    window.makeKeyAndOrderFront(None);
}
