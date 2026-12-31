#[path = "../src/app.rs"]
mod app;
#[path = "../src/browsers.rs"]
mod browsers;
#[path = "../src/requests.rs"]
mod requests;
#[path = "../src/ui.rs"]
mod ui;

mod delegate {
    include!("../src/ui/delegate.rs");
    use objc2_foundation::{NSIndexSet, NSPoint};

    define_class!(
        #[unsafe(super = NSObject)]
        #[thread_kind = MainThreadOnly]
        #[ivars = Cell<NSInteger>]
        struct ChooserRows;

        unsafe impl NSObjectProtocol for ChooserRows {}

        unsafe impl NSTableViewDataSource for ChooserRows {
            #[unsafe(method(numberOfRowsInTableView:))]
            fn number_of_rows(&self, _table: &NSTableView) -> NSInteger {
                self.ivars().get()
            }
        }
    );

    fn assert_chooser_scroll(delegate: &Delegate, chooser: &ui::Chooser, long_url: &str) {
        let mtm = delegate.mtm();
        let table = &chooser.table;
        let rows = ChooserRows::alloc(mtm).set_ivars(Cell::new(12));
        let rows: Retained<ChooserRows> = unsafe { msg_send![super(rows), init] };
        unsafe { table.setDataSource(Some(ProtocolObject::from_ref(&*rows))) };
        let content = crate::app::ChooserContent {
            preview: NSString::from_str(long_url),
            domain: Some("example.invalid".into()),
            selected_row: 0,
            count: 1,
            profile_notice: Some(browsers::ProfileNotice::NoProfiles),
        };
        let update = |count| {
            rows.ivars().set(count);
            chooser.update(Some(&content), count as usize, true, false, mtm);
            chooser
                .window
                .contentView()
                .unwrap()
                .layoutSubtreeIfNeeded();
        };
        update(12);
        assert_eq!(table.rowHeight(), 44.0);
        let scroll = table.enclosingScrollView().unwrap();
        assert_eq!(scroll.verticalScrollElasticity(), NSScrollElasticity::None);
        let fifth = table.rectOfRow(4);
        let visible = table.visibleRect();
        assert_eq!(visible.origin.y, 0.0);
        assert!(fifth.origin.y + fifth.size.height <= visible.size.height);
        let assert_scroll_end = |count: NSInteger| {
            table.scrollPoint(NSPoint::new(0.0, 10_000.0));
            let visible = table.visibleRect();
            let last = table.rectOfRow(count - 1);
            let blank_space =
                visible.origin.y + visible.size.height - last.origin.y - last.size.height;
            assert!(
                blank_space.abs() < 1.0,
                "{count} rows: visible {visible:?}, final row {last:?}"
            );
        };
        assert_scroll_end(12);
        update(2);
        assert_scroll_end(2);
        assert_eq!(table.visibleRect().origin.y, 0.0);
        unsafe { table.setDataSource(Some(ProtocolObject::from_ref(delegate))) };
        chooser.update(None, 0, false, false, mtm);
    }

    fn timeout_preferences(enabled: bool, browser_id: &str, excluded: &[String]) {
        preferences(enabled, browser_id, excluded, &[]);
    }

    fn preferences(enabled: bool, browser_id: &str, excluded: &[String], rules: &[browsers::Rule]) {
        let ids: Vec<_> = excluded.iter().map(|id| NSString::from_str(id)).collect();
        let values = objc2_foundation::NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                ns_string!("BrowserProfilesEnabled"),
                ns_string!("AutoOpenEnabled"),
                ns_string!("AutoOpenSeconds"),
                ns_string!("AutoOpenBrowser"),
                ns_string!("ExcludedBrowsers"),
                ns_string!("RoutingRules"),
            ],
            &[
                &*objc2_foundation::NSNumber::new_bool(false),
                &*objc2_foundation::NSNumber::new_bool(enabled),
                &*objc2_foundation::NSNumber::new_f64(60.0),
                &*NSString::from_str(browser_id),
                &*NSArray::from_retained_slice(&ids),
                &*browsers::rule_values(rules),
            ],
        );
        let defaults = objc2_foundation::NSUserDefaults::standardUserDefaults();
        unsafe {
            defaults.removeVolatileDomainForName(objc2_foundation::NSArgumentDomain);
            defaults.setVolatileDomain_forName(&values, objc2_foundation::NSArgumentDomain);
        }
    }

    pub fn smoke_test() {
        autoreleasepool(|_| {
            timeout_preferences(
                false,
                "",
                &browsers::exclusions().into_iter().collect::<Vec<_>>(),
            );
        });
        if std::env::args().any(|argument| argument == "--all-excluded") {
            autoreleasepool(|_| {
                let ids: Vec<_> = browsers::discover_all()
                    .into_iter()
                    .map(|browser| browser.id)
                    .collect();
                timeout_preferences(false, "", &ids);
            });
        }
        let will_launch = RcBlock::new(|_notification: std::ptr::NonNull<NSNotification>| {
            with_delegate(|delegate| {
                assert!(!delegate.ivars().ready.get());
                let url = NSURL::URLWithString(ns_string!("https://example.invalid/cold-launch"))
                    .unwrap();
                let urls = NSArray::from_retained_slice(&[url]);
                delegate.open_urls(
                    sel!(application:openURLs:),
                    &NSApplication::sharedApplication(delegate.mtm()),
                    &urls,
                );
            });
        });
        let center = objc2_foundation::NSNotificationCenter::defaultCenter();
        let _will_token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
                None,
                &will_launch,
            )
        };
        let observer = RcBlock::new(|_notification: std::ptr::NonNull<NSNotification>| {
            on_main(|| {
                let _ = std::panic::take_hook();
                with_delegate(|delegate| {
                    let state = delegate.ivars();
                    assert!(state.ready.get());
                    assert!(!state.showing_rejection.replace(true));
                    delegate.rejected_link(Rejection::Full);
                    delegate.rejected_link(Rejection::Unsupported);
                    assert!(state.showing_rejection.replace(false));
                    let chooser = state.chooser.get().unwrap();
                    assert!(state.timeout.borrow().is_none());
                    if let Some(browser) = (0..state.app.browser_count())
                        .filter_map(|index| state.app.browser(index))
                        .find(|browser| {
                            matches!(
                                state.app.timeout_browser(&browser.id),
                                SavedTarget::Unique(_)
                            )
                        })
                    {
                        let exclusions: Vec<_> = browsers::exclusions().into_iter().collect();
                        delegate.cancel_request(sel!(cancelRequest:), None);
                        timeout_preferences(true, &browser.id, &exclusions);
                        let file = ns_string!("file://localhost/tmp/local%20page.HTML");
                        let files =
                            NSArray::from_retained_slice(&[NSURL::URLWithString(file).unwrap()]);
                        delegate.open_urls(
                            sel!(application:openURLs:),
                            &NSApplication::sharedApplication(delegate.mtm()),
                            &files,
                        );
                        assert!(state.app.has_pending());
                        assert_eq!(&*chooser.preview.stringValue(), file);
                        assert!(chooser.remember.isHidden());
                        assert!(state.timeout.borrow().is_none());
                        assert!(state.countdown.borrow().is_none());
                        delegate.cancel_request(sel!(cancelRequest:), None);
                        let urls = NSArray::from_retained_slice(&[NSURL::URLWithString(
                            ns_string!("https://example.invalid/timeout"),
                        )
                        .unwrap()]);
                        delegate.open_urls(
                            sel!(application:openURLs:),
                            &NSApplication::sharedApplication(delegate.mtm()),
                            &urls,
                        );
                        assert!(state.timeout.borrow().as_ref().unwrap().isValid());
                        assert!(state.timeout_monitor.borrow().is_some());
                        let content = chooser.window.contentView().unwrap();
                        content.layoutSubtreeIfNeeded();
                        let checkbox_frame = chooser
                            .remember
                            .convertRect_toView(chooser.remember.bounds(), Some(&content));
                        let open_frame = chooser
                            .open
                            .convertRect_toView(chooser.open.bounds(), Some(&content));
                        let timer = state.timeout.borrow().as_ref().unwrap().clone();
                        let countdown = state.countdown.borrow().as_ref().unwrap().clone();
                        timer.setFireDate(&objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(
                            3.0,
                        ));
                        countdown.fire();
                        assert!(chooser.message.stringValue().to_string().contains("in 3s."));
                        content.layoutSubtreeIfNeeded();
                        assert_eq!(
                            chooser
                                .remember
                                .convertRect_toView(chooser.remember.bounds(), Some(&content)),
                            checkbox_frame
                        );
                        delegate.selection_changed(sel!(tableViewSelectionDidChange:), &*unsafe {
                            NSNotification::notificationWithName_object(
                                ns_string!("NSTableViewSelectionDidChangeNotification"),
                                Some(&chooser.table),
                            )
                        });
                        assert!(!timer.isValid());
                        assert!(!countdown.isValid());
                        assert!(state.countdown.borrow().is_none());
                        assert!(state.timeout.borrow().is_none());
                        assert!(state.timeout_monitor.borrow().is_none());
                        content.layoutSubtreeIfNeeded();
                        assert_eq!(
                            chooser
                                .remember
                                .convertRect_toView(chooser.remember.bounds(), Some(&content)),
                            checkbox_frame
                        );
                        assert_eq!(
                            chooser
                                .open
                                .convertRect_toView(chooser.open.bounds(), Some(&content)),
                            open_frame
                        );
                        delegate.refresh_chooser(true);
                        assert!(state.timeout.borrow().is_none());
                        delegate.timeout_fired(sel!(timeoutFired:), &timer);
                        assert!(!state.app.busy());
                        assert!(state.app.has_pending());
                        delegate.cancel_request(sel!(cancelRequest:), None);
                        delegate.open_urls(
                            sel!(application:openURLs:),
                            &NSApplication::sharedApplication(delegate.mtm()),
                            &urls,
                        );
                        let timer = state.timeout.borrow().as_ref().unwrap().clone();
                        let mut excluded = exclusions.clone();
                        excluded.push(browser.id.clone());
                        timeout_preferences(true, "io.github.choobro.missing-browser", &excluded);
                        timer.fire();
                        assert!(state.timeout.borrow().is_none());
                        assert!(!state.app.busy());
                        assert!(state.app.has_pending());
                        let rules = [browsers::Rule {
                            kind: browsers::MatchKind::Domain,
                            pattern: "example.invalid".into(),
                            target_key: "io.github.choobro.missing-browser".into(),
                        }];
                        preferences(true, &browser.id, &exclusions, &rules);
                        let mixed = NSArray::from_retained_slice(&[
                            urls.objectAtIndex(0),
                            NSURL::URLWithString(ns_string!("https://unruled.invalid")).unwrap(),
                        ]);
                        for (links, notice) in [
                            (&urls, "saved by your rule is unavailable"),
                            (&mixed, "don’t share the same rule target"),
                        ] {
                            delegate.cancel_request(sel!(cancelRequest:), None);
                            delegate.open_urls(
                                sel!(application:openURLs:),
                                &NSApplication::sharedApplication(delegate.mtm()),
                                links,
                            );
                            assert!(chooser.window.isVisible());
                            assert!(chooser.message.stringValue().to_string().contains(notice));
                            assert!(state.timeout.borrow().is_none());
                            assert!(!state.app.busy());
                        }
                        timeout_preferences(false, "", &exclusions);
                    }
                    assert!(chooser.window.isVisible());
                    assert!(
                        chooser.window.accessibilityCloseButton().is_none(),
                        "the accessory chooser must be a transient popup for window managers"
                    );
                    assert!(chooser.cancel.isEnabled());
                    assert_eq!(chooser.copy.action(), Some(sel!(copyLink:)));
                    assert_eq!(chooser.copy.keyEquivalent().to_string(), "c");
                    assert_eq!(
                        chooser.copy.keyEquivalentModifierMask(),
                        NSEventModifierFlags::Command
                    );
                    assert!(!chooser.window.isReleasedWhenClosed());
                    assert!(chooser.window.contentViewController().is_some());
                    assert_eq!(chooser.open.action(), Some(sel!(openBrowser:)));
                    assert_eq!(chooser.open.isEnabled(), state.app.browser_count() > 0);
                    if chooser.open.isEnabled() {
                        assert_eq!(chooser.open.keyEquivalent().to_string(), "\r");
                    }
                    if std::env::args().any(|argument| argument == "--all-excluded") {
                        assert_eq!(state.app.browser_count(), 0);
                        assert!(chooser.copy.isEnabled());
                        assert!(chooser.cancel.isEnabled());
                        assert!(
                            chooser
                                .message
                                .stringValue()
                                .to_string()
                                .contains("No enabled browsers")
                        );
                    }
                    assert_eq!(chooser.cancel.action(), Some(sel!(cancelRequest:)));
                    assert_eq!(chooser.cancel.keyEquivalent().to_string(), "\u{1b}");
                    assert!(state.settings.borrow().is_none());
                    delegate.cancel_request(sel!(cancelRequest:), None);
                    assert!(!state.app.has_pending());
                    assert!(!chooser.window.isVisible());
                    delegate.show_settings(sel!(showSettings:), None);
                    {
                        let settings = state.settings.borrow();
                        let settings = settings.as_ref().unwrap();
                        assert!(settings.window.isVisible());
                        assert_eq!(settings.profiles.state(), NSControlStateValueOff);
                        assert_eq!(
                            settings.profiles.action(),
                            Some(sel!(toggleBrowserProfiles:))
                        );
                        assert_eq!(settings.auto_open.state(), NSControlStateValueOff);
                        assert!(settings.timeout_details.isHidden());
                        if let Some(browser) = state.app.settings_browser(0) {
                            let exclusions: Vec<_> = browsers::exclusions().into_iter().collect();
                            timeout_preferences(true, &browser.id, &exclusions);
                            delegate.update_timeout_settings();
                            assert_eq!(settings.auto_open.state(), NSControlStateValueOn);
                            assert!(!settings.timeout_details.isHidden());
                            let content = settings.window.contentView().unwrap();
                            content.layoutSubtreeIfNeeded();
                            let field = settings.timeout_seconds.convertRect_toView(
                                settings.timeout_seconds.bounds(),
                                Some(&content),
                            );
                            assert!(field.size.width >= 69.0);
                            assert!(field.origin.x >= 0.0 && field.origin.y >= 0.0);
                            snapshot(&content, ns_string!("target/native-timeout-settings.png"));
                            timeout_preferences(false, "", &exclusions);
                            delegate.update_timeout_settings();
                        }
                        assert!(settings.window.accessibilityCloseButton().is_some());
                        assert!(!settings.window.isReleasedWhenClosed());
                        assert!(settings.window.contentViewController().is_some());
                        assert_eq!(settings.make_default.action(), Some(sel!(makeDefault:)));
                        assert_eq!(
                            settings.default_warning.isHidden(),
                            browsers::is_default_browser()
                        );
                        assert_eq!(
                            settings.default_warning.textColor().as_deref(),
                            Some(&*NSColor::systemRedColor())
                        );
                        assert!(
                            settings
                                .default_warning
                                .stringValue()
                                .to_string()
                                .contains("must be your default browser")
                        );
                        settings.set_status(true, "Waiting for macOS approval…");
                        assert!(!settings.make_default.isEnabled());
                        assert_eq!(
                            settings.default_warning.isHidden(),
                            browsers::is_default_browser()
                        );
                        settings.set_status(false, &browsers::default_status());
                        assert!(settings.make_default.isEnabled());
                        let content = settings.window.contentView().unwrap();
                        assert!(
                            content.wantsLayer(),
                            "settings content must use native layer backing"
                        );
                        content.layoutSubtreeIfNeeded();
                        assert!(content.frame().size.height > 0.0);
                        assert_eq!(
                            settings.table.numberOfRows(),
                            state.app.settings_browser_count() as isize
                        );
                        assert_eq!(settings.table.tableColumns().len(), 2);
                        assert!(
                            settings
                                .table
                                .registeredDraggedTypes()
                                .iter()
                                .any(|drag_type| &*drag_type == ui::browser_drag_type())
                        );
                        assert!(
                            delegate
                                .tableView_pasteboardWriterForRow(&chooser.table, 0)
                                .is_none()
                        );
                        assert!(
                            delegate
                                .tableView_pasteboardWriterForRow(&settings.table, -1)
                                .is_none()
                        );
                        assert!(
                            delegate
                                .tableView_pasteboardWriterForRow(
                                    &settings.table,
                                    settings.table.numberOfRows()
                                )
                                .is_none()
                        );
                        let writer = delegate.tableView_pasteboardWriterForRow(&settings.table, 0);
                        assert_eq!(
                            writer.is_some(),
                            browsers::manual_order() && settings.table.numberOfRows() > 0
                        );
                        if let Some(writer) = writer {
                            let pasteboard = NSPasteboard::pasteboardWithUniqueName();
                            assert!(
                                pasteboard.writeObjects(&NSArray::from_retained_slice(&[writer]))
                            );
                            assert_eq!(
                                pasteboard
                                    .stringForType(ui::browser_drag_type())
                                    .unwrap()
                                    .to_string(),
                                state.app.settings_browser(0).unwrap().path
                            );
                            pasteboard.clearContents();
                        }
                        if let Some(browser) = state.app.settings_browser(0) {
                            let count = state.app.settings_browser_count();
                            let expected =
                                (browsers::manual_order() && count > 1).then_some((0, count - 1));
                            assert_eq!(
                                state.app.browser_drop_destination(&browser.path, count),
                                expected
                            );
                            assert!(
                                state
                                    .app
                                    .browser_drop_destination(&browser.path, 0)
                                    .is_none()
                            );
                            assert!(
                                state
                                    .app
                                    .browser_drop_destination(&browser.path, count + 1)
                                    .is_none()
                            );
                            assert!(
                                state
                                    .app
                                    .browser_drop_destination("/Missing.app", count)
                                    .is_none()
                            );
                            assert_eq!(state.app.settings_browser(0).unwrap().path, browser.path);
                        }
                        assert_eq!(settings.sort.action(), Some(sel!(changeBrowserSort:)));
                        assert_eq!(settings.move_up.action(), Some(sel!(moveBrowserUp:)));
                        assert_eq!(settings.move_down.action(), Some(sel!(moveBrowserDown:)));
                        assert!(settings.move_up.image().is_some());
                        assert!(settings.move_down.image().is_some());
                        assert_eq!(
                            settings.move_up.imagePosition(),
                            NSCellImagePosition::ImageOnly
                        );
                        assert!(settings.table.frame().size.height >= 320.0);
                        if settings.table.numberOfRows() >= 7 {
                            let seventh_row = settings.table.rectOfRow(6);
                            let visible = settings.table.visibleRect();
                            assert!(
                                seventh_row.origin.y + seventh_row.size.height
                                    <= visible.origin.y + visible.size.height
                            );
                        }
                        let table_frame = settings
                            .table
                            .enclosingScrollView()
                            .unwrap()
                            .convertRect_toView(
                                settings.table.enclosingScrollView().unwrap().bounds(),
                                Some(&content),
                            );
                        let up_frame = settings
                            .move_up
                            .convertRect_toView(settings.move_up.bounds(), Some(&content));
                        let root = content
                            .subviews()
                            .objectAtIndex(0)
                            .downcast::<NSStackView>()
                            .unwrap();
                        let default_section = root
                            .arrangedSubviews()
                            .lastObject()
                            .unwrap()
                            .downcast::<NSStackView>()
                            .unwrap();
                        assert!(
                            default_section
                                .arrangedSubviews()
                                .iter()
                                .any(|view| &*view == settings.status.as_ref())
                        );
                        let default_header = default_section
                            .arrangedSubviews()
                            .objectAtIndex(0)
                            .downcast::<NSStackView>()
                            .unwrap();
                        assert!(
                            default_header
                                .arrangedSubviews()
                                .iter()
                                .any(|view| &*view == settings.make_default.as_ref())
                        );
                        let heading = default_header
                            .arrangedSubviews()
                            .objectAtIndex(0)
                            .downcast::<NSTextField>()
                            .unwrap();
                        assert_eq!(heading.stringValue().to_string(), "Default browser");
                        let default_frame = default_section
                            .convertRect_toView(default_section.bounds(), Some(&content));
                        assert!(
                            default_frame.origin.y + default_frame.size.height
                                < table_frame.origin.y
                        );
                        assert!(root.arrangedSubviews().iter().any(|view| {
                            view.downcast::<NSBox>()
                                .is_ok_and(|divider| divider.boxType() == NSBoxType::Separator)
                        }));
                        assert!(up_frame.origin.x >= table_frame.origin.x + table_frame.size.width);
                        assert!(
                            up_frame.origin.x + up_frame.size.width
                                <= content.bounds().size.width - 23.9
                        );
                        if let Some(browser) = state.app.settings_browser(0) {
                            for enabled in [false, true] {
                                let view = ui::browser_toggle(
                                    &browser,
                                    0,
                                    enabled,
                                    true,
                                    &settings.table,
                                    delegate,
                                );
                                let toggle = view
                                    .subviews()
                                    .objectAtIndex(0)
                                    .downcast::<NSButton>()
                                    .unwrap();
                                assert_eq!(toggle.action(), Some(sel!(toggleBrowser:)));
                                assert_eq!(toggle.state() == NSControlStateValueOn, enabled);
                                assert_eq!(toggle.tag(), 0);
                                assert!(
                                    NSAccessibility::accessibilityLabel(&*toggle)
                                        .unwrap()
                                        .to_string()
                                        .contains(&browser.name)
                                );
                            }
                            let cell = ui::browser_cell(&browser, &settings.table, 0.0, false)
                                .downcast::<NSTableCellView>()
                                .unwrap();
                            assert_eq!(
                                unsafe { cell.textField() }
                                    .unwrap()
                                    .stringValue()
                                    .to_string(),
                                browser.name
                            );
                            assert!(unsafe { cell.imageView() }.unwrap().image().is_some());
                        }
                        for manual in [false, true] {
                            settings.update(0, manual);
                            assert_eq!(settings.sort.indexOfSelectedItem(), isize::from(manual));
                            let count = settings.table.numberOfRows();
                            for row in 0..count {
                                settings.table.selectRowIndexes_byExtendingSelection(
                                    &NSIndexSet::indexSetWithIndex(row as usize),
                                    false,
                                );
                                assert_eq!(settings.move_up.isEnabled(), manual && row > 0);
                                assert_eq!(
                                    settings.move_down.isEnabled(),
                                    manual && row + 1 < count
                                );
                            }
                            if manual {
                                settings.update(0, manual);
                                snapshot(&content, ns_string!("target/native-manual-settings.png"));
                            }
                        }
                        settings.update(0, browsers::manual_order());
                        check_cell_reuse(delegate, &settings.table);
                        unsafe { settings.table.setDataSource(None) };
                        settings.update(0, true);
                        assert_eq!(settings.table.numberOfRows(), 0);
                        assert!(!settings.move_up.isEnabled());
                        assert!(!settings.move_down.isEnabled());
                        unsafe {
                            settings
                                .table
                                .setDataSource(Some(ProtocolObject::from_ref(delegate)))
                        };
                        settings.update(0, browsers::manual_order());
                        snapshot(&content, ns_string!("target/native-settings.png"));
                        settings.default_warning.setHidden(false);
                        content.layoutSubtreeIfNeeded();
                        assert!(settings.table.frame().size.height >= 320.0);
                        snapshot(&content, ns_string!("target/native-default-warning.png"));
                        settings.set_status(false, &browsers::default_status());
                        settings.window.close();
                        assert!(!settings.window.isVisible());
                        assert_eq!(settings.window.title().to_string(), "ChooBro Settings");
                        let content = settings.window.contentView().unwrap();
                        assert_eq!(settings.tabs.segmentCount(), 3);
                        assert!(settings.profiles_pane.isHidden());
                        settings.select_tab(2);
                        assert!(!settings.profiles_pane.isHidden());
                        assert!(settings.browsers_pane.isHidden());
                        assert!(settings.rules_pane.isHidden());
                        assert!(
                            settings
                                .profile_actions
                                .iter()
                                .all(|button| !button.isEnabled())
                        );
                        assert_eq!(
                            settings
                                .profile_actions
                                .each_ref()
                                .map(|button| button.action()),
                            [
                                Some(sel!(openProfilePrivacy:)),
                                Some(sel!(chooseChromeFolder:)),
                                Some(sel!(chooseChromeBetaFolder:))
                            ]
                        );
                        settings.update_profile_setup(true, None, false);
                        assert!(settings.profile_actions[2].isHidden());
                        settings.update_profile_setup(true, None, true);
                        assert!(!settings.profile_actions[2].isHidden());
                        assert!(
                            settings
                                .profile_actions
                                .iter()
                                .all(|button| button.isEnabled())
                        );
                        settings.update_profile_setup(false, None, false);
                        content.layoutSubtreeIfNeeded();
                        snapshot(&content, ns_string!("target/native-profile-settings.png"));
                        settings.select_tab(0);
                        assert_eq!(settings.tabs.selectedSegment(), 0);
                        assert!(!settings.browsers_pane.isHidden());
                        assert!(settings.rules_pane.isHidden());
                        assert_eq!(settings.remove_rule.action(), Some(sel!(removeRule:)));
                        settings.select_tab(1);
                        assert_eq!(settings.tabs.selectedSegment(), 1);
                        assert!(settings.browsers_pane.isHidden());
                        assert!(!settings.rules_pane.isHidden());
                        content.layoutSubtreeIfNeeded();
                        assert!(settings.rules_table.frame().size.height >= 220.0);
                        assert_eq!(settings.rules_table.numberOfRows(), 0);
                        assert!(!settings.rules_hint.isHidden());
                        assert!(!settings.remove_rule.isEnabled());
                        settings
                            .rule_domain
                            .setStringValue(ns_string!("bad domain"));
                        delegate.add_rule(sel!(addRule:), None);
                        assert!(!settings.rule_error.isHidden());
                        assert_eq!(settings.rules_table.numberOfRows(), 0);
                        let exclusions: Vec<_> = browsers::exclusions().into_iter().collect();
                        let missing = "io.github.choobro.missing-browser";
                        let mut rules = vec![browsers::Rule {
                            kind: browsers::MatchKind::Domain,
                            pattern: "*.example.org".into(),
                            target_key: missing.into(),
                        }];
                        preferences(false, "", &exclusions, &rules);
                        state.app.refresh_settings(None);
                        delegate.update_rules_settings(Some(0));
                        assert_eq!(settings.rules_table.numberOfRows(), 1);
                        assert!(settings.rules_hint.isHidden());
                        assert!(settings.remove_rule.isEnabled());
                        let cell = settings
                            .rules_table
                            .viewAtColumn_row_makeIfNecessary(0, 0, true)
                            .unwrap()
                            .downcast::<NSTableCellView>()
                            .unwrap();
                        assert_eq!(
                            unsafe { cell.textField() }
                                .unwrap()
                                .stringValue()
                                .to_string(),
                            "*.example.org"
                        );
                        let popup = settings
                            .rules_table
                            .viewAtColumn_row_makeIfNecessary(1, 0, true)
                            .unwrap()
                            .subviews()
                            .objectAtIndex(0)
                            .downcast::<NSPopUpButton>()
                            .unwrap();
                        assert!(popup.title().to_string().starts_with("Unavailable"));
                        assert!(!popup.itemAtIndex(0).unwrap().isEnabled());
                        assert_eq!(popup.action(), Some(sel!(changeRuleTarget:)));
                        rules.extend((0..12).map(|index| browsers::Rule {
                            kind: browsers::MatchKind::Domain,
                            pattern: format!("rule-{index}.example.org"),
                            target_key: missing.into(),
                        }));
                        preferences(false, "", &exclusions, &rules);
                        state.app.refresh_settings(None);
                        delegate.update_rules_settings(Some(0));
                        check_rule_scrollbar(settings);
                        timeout_preferences(false, "", &exclusions);
                        state.app.refresh_settings(None);
                        delegate.update_rules_settings(None);
                        assert_eq!(settings.rules_table.numberOfRows(), 0);
                        assert!(!settings.remove_rule.isEnabled());
                        if let Some(browser) = state.app.settings_browser(0) {
                            let fake = browsers::Browser {
                                id: "io.github.choobro.test-browser".into(),
                                ..browser
                            };
                            let work = browsers::Browser {
                                name: "Test Browser — Work".into(),
                                profile: Some("Default".into()),
                                ..fake.clone()
                            };
                            let personal = browsers::Browser {
                                name: "Test Browser — Work (io.github.choobro.test-browser)".into(),
                                profile: Some("Profile 1".into()),
                                ..fake.clone()
                            };
                            let other = browsers::Browser {
                                id: "io.github.choobro.test-other-browser".into(),
                                name: work.name.clone(),
                                ..fake.clone()
                            };
                            let browsers = [fake, work, personal, other];
                            let keys = browsers.each_ref().map(browsers::Browser::target_key);
                            settings.update_rules(&browsers, None);
                            assert_eq!(settings.rule_browser.numberOfItems(), 5);
                            let mut titles = std::collections::BTreeSet::new();
                            for (index, key) in keys.iter().enumerate() {
                                let item = settings
                                    .rule_browser
                                    .itemAtIndex(index as isize + 1)
                                    .unwrap();
                                let value = item
                                    .representedObject()
                                    .unwrap()
                                    .downcast::<NSString>()
                                    .unwrap();
                                assert_eq!(value.to_string(), *key);
                                assert!(titles.insert(item.title().to_string().to_lowercase()));
                            }
                        }
                        settings.select_tab(0);
                    }
                    delegate.show_settings(sel!(showSettings:), None);
                    assert!(state.settings.borrow().as_ref().unwrap().window.isVisible());
                    if state.app.settings_browser_count() > 1 {
                        let table = state.settings.borrow().as_ref().unwrap().table.clone();
                        table.selectRowIndexes_byExtendingSelection(
                            &NSIndexSet::indexSetWithIndex(1),
                            false,
                        );
                        let selected_path = state.app.settings_browser(1).unwrap().path;
                        delegate.show_settings(sel!(showSettings:), None);
                        assert_eq!(&*state.settings.borrow().as_ref().unwrap().table, &*table);
                        assert_eq!(
                            state
                                .app
                                .settings_browser(table.selectedRow() as usize)
                                .unwrap()
                                .path,
                            selected_path
                        );
                    }
                    let url = NSURL::URLWithString(ns_string!(
                        "https://example.invalid/a%2Fb?x=a%26b#test"
                    ))
                    .unwrap();
                    let urls = NSArray::from_retained_slice(&[url]);
                    let application = NSApplication::sharedApplication(delegate.mtm());
                    delegate.open_urls(sel!(application:openURLs:), &application, &urls);
                    assert!(chooser.window.isVisible());
                    let backdrop = chooser
                        .window
                        .contentView()
                        .unwrap()
                        .downcast::<NSVisualEffectView>()
                        .expect("chooser content must be a native visual effect view");
                    assert!(backdrop.wantsLayer());
                    assert_eq!(
                        backdrop.blendingMode(),
                        NSVisualEffectBlendingMode::BehindWindow
                    );
                    assert!(!chooser.window.isOpaque());
                    backdrop.layoutSubtreeIfNeeded();
                    assert!(chooser.table.visibleRect().size.height >= chooser.table.rowHeight());
                    assert!(chooser.table.frame().size.width > 0.0);
                    assert_eq!(
                        chooser.table.numberOfRows(),
                        state.app.browser_count() as isize
                    );
                    assert_eq!(
                        chooser.preview.stringValue().to_string(),
                        "https://example.invalid/a%2Fb?x=a%26b#test"
                    );
                    assert!(chooser.profile_details.isHidden());
                    if state.app.browser_count() > 1 {
                        chooser
                            .table
                            .scrollRowToVisible(state.app.browser_count() as isize - 1);
                        let content = chooser.window.contentView().unwrap();
                        content.layoutSubtreeIfNeeded();
                        chooser.update(
                            Some(&crate::app::ChooserContent {
                                preview: state.app.preview().unwrap(),
                                domain: Some("example.invalid".into()),
                                selected_row: 0,
                                count: 1,
                                profile_notice: Some(browsers::ProfileNotice::PermissionDenied(
                                    vec!["Chrome", "Chrome Beta"],
                                )),
                            }),
                            state.app.browser_count(),
                            false,
                            false,
                            delegate.mtm(),
                        );
                        content.layoutSubtreeIfNeeded();
                        assert!(!chooser.profile_details.isHidden());
                        assert_eq!(
                            chooser.profile_details.action(),
                            Some(sel!(showProfileSettings:))
                        );
                        let selected = chooser.table.rectOfRow(0);
                        let visible = chooser.table.visibleRect();
                        assert!(selected.origin.y >= visible.origin.y);
                        assert!(
                            selected.origin.y + selected.size.height
                                <= visible.origin.y + visible.size.height
                        );
                    }
                    unsafe { chooser.table.setDataSource(None) };
                    chooser.table.reloadData();
                    assert_eq!(chooser.table.numberOfRows(), 0);
                    unsafe {
                        chooser
                            .table
                            .setDataSource(Some(ProtocolObject::from_ref(delegate)))
                    };
                    chooser.window.orderOut(None);
                    delegate.show_profile_settings(sel!(showProfileSettings:), None);
                    assert_eq!(
                        state
                            .settings
                            .borrow()
                            .as_ref()
                            .unwrap()
                            .tabs
                            .selectedSegment(),
                        2
                    );
                    assert_eq!(
                        chooser.table.numberOfRows(),
                        state.app.browser_count() as isize
                    );
                    assert!(state.settings.borrow().as_ref().unwrap().window.isVisible());
                    assert!(!chooser.window.isVisible());
                    delegate.refresh_chooser(true);
                    assert_eq!(
                        chooser.preview.stringValue().to_string(),
                        "https://example.invalid/a%2Fb?x=a%26b#test"
                    );
                    assert!(!chooser.remember.isHidden());
                    assert_eq!(chooser.remember.state(), NSControlStateValueOff);
                    assert!(
                        chooser
                            .remember
                            .title()
                            .to_string()
                            .contains("example.invalid")
                    );
                    snapshot(
                        &chooser.window.contentView().unwrap(),
                        ns_string!("target/native-chooser.png"),
                    );
                    if chooser.table.numberOfRows() > 1 {
                        chooser.table.selectRowIndexes_byExtendingSelection(
                            &NSIndexSet::indexSetWithIndex(1),
                            false,
                        );
                    }
                    let selected = chooser.table.selectedRow();
                    delegate.open_urls(sel!(application:openURLs:), &application, &urls);
                    assert_eq!(chooser.table.selectedRow(), selected);
                    assert!(state.app.begin_dispatch(None).is_some());
                    delegate.set_busy(true);
                    assert!(!chooser.open.isEnabled());
                    assert!(!chooser.copy.isEnabled());
                    assert!(state.app.busy());
                    assert!(state.app.has_pending());
                    assert!(
                        !chooser.window.isVisible(),
                        "dismiss the chooser before asking macOS to activate the browser"
                    );
                    delegate.refresh_chooser(true);
                    assert!(
                        !chooser.window.isVisible(),
                        "an in-flight handoff must not present the chooser again"
                    );
                    delegate.dispatch_finished(false, "Test Browser");
                    assert!(chooser.window.isVisible());
                    assert_eq!(chooser.open.isEnabled(), state.app.browser_count() > 0);
                    assert!(chooser.copy.isEnabled());
                    assert_eq!(chooser.table.selectedRow(), selected);
                    assert!(
                        chooser
                            .message
                            .stringValue()
                            .to_string()
                            .contains("Could not open Test Browser")
                    );
                    chooser.dispatch_failed("Firefox Developer Edition", delegate.mtm());
                    let content = chooser.window.contentView().unwrap();
                    content.layoutSubtreeIfNeeded();
                    assert!(chooser.message.cell().unwrap().wraps());
                    assert!(!chooser.message.isSelectable());
                    assert!(chooser.message.frame().size.height > 20.0);
                    assert!(chooser.message.frame().size.width <= 437.0);
                    assert!(state.app.begin_dispatch(None).is_some());
                    delegate.set_busy(true);
                    assert!(!chooser.window.isVisible());
                    delegate.dispatch_finished(true, "Test Browser");
                    assert!(state.app.has_pending());
                    assert!(chooser.window.isVisible());
                    assert!(state.app.begin_dispatch(None).is_some());
                    delegate.set_busy(true);
                    assert!(!chooser.window.isVisible());
                    delegate.dispatch_finished(true, "Test Browser");
                    assert!(!state.app.has_pending());
                    assert!(!chooser.window.isVisible());
                    assert!(chooser.preview.stringValue().is_empty());
                    let long_url =
                        format!("https://example.invalid/{}", "a%2Fb%3Dc%26d".repeat(1000));
                    let wrapper = format!(
                        "https://na01.safelinks.protection.outlook.com/?url={}&data=token",
                        long_url.replace('%', "%25")
                    );
                    let url = NSURL::URLWithString(&objc2_foundation::NSString::from_str(&wrapper))
                        .unwrap();
                    delegate.open_urls(
                        sel!(application:openURLs:),
                        &application,
                        &NSArray::from_retained_slice(&[url]),
                    );
                    let content = chooser.window.contentView().unwrap();
                    content.layoutSubtreeIfNeeded();
                    chooser.window.displayIfNeeded();
                    assert!(
                        (content.frame().size.width - 480.0).abs() < 1.0,
                        "a long URL must not widen the chooser: {:?}",
                        content.frame()
                    );
                    let preview_rect = chooser
                        .preview
                        .alignmentRectForFrame(chooser.preview.frame());
                    assert!(
                        preview_rect.size.width <= 433.0,
                        "preview alignment rect: {preview_rect:?}"
                    );
                    assert!(
                        chooser.preview.frame().size.height > 20.0,
                        "a long URL must wrap onto multiple lines"
                    );
                    assert!(!chooser.preview.cell().unwrap().usesSingleLineMode());
                    assert!(chooser.preview.cell().unwrap().wraps());
                    assert!(chooser.preview.cell().unwrap().truncatesLastVisibleLine());
                    assert!(!chooser.preview.isSelectable());
                    assert!(!chooser.preview.isEditable());
                    assert!(!chooser.preview.acceptsFirstResponder());
                    assert_eq!(chooser.preview.maximumNumberOfLines(), 3);
                    assert_eq!(chooser.preview.toolTip().unwrap().to_string(), long_url);
                    assert_eq!(chooser.preview.stringValue().to_string(), long_url);
                    let pasteboard = NSPasteboard::pasteboardWithUniqueName();
                    delegate.copy_link_to(&pasteboard);
                    assert_eq!(
                        pasteboard
                            .stringForType(ns_string!("public.utf8-plain-text"))
                            .unwrap()
                            .to_string(),
                        long_url
                    );
                    assert_eq!(chooser.message.stringValue().to_string(), "Link copied.");
                    assert!(!state.app.busy());
                    assert_eq!(state.app.preview().unwrap().to_string(), long_url);
                    let open_frame = chooser
                        .open
                        .convertRect_toView(chooser.open.bounds(), Some(&content));
                    assert!(
                        open_frame.origin.x + open_frame.size.width <= content.frame().size.width
                    );
                    assert!(open_frame.origin.y >= 0.0);
                    let copy_frame = chooser
                        .copy
                        .convertRect_toView(chooser.copy.bounds(), Some(&content));
                    assert!(copy_frame.origin.x >= 0.0);
                    assert!(
                        copy_frame.origin.x + copy_frame.size.width <= content.frame().size.width
                    );
                    assert!(copy_frame.origin.y >= 0.0);
                    snapshot(&content, ns_string!("target/native-long-url.png"));
                    delegate.cancel_request(sel!(cancelRequest:), None);
                    delegate.copy_link_to(&pasteboard);
                    assert_eq!(
                        pasteboard
                            .stringForType(ns_string!("public.utf8-plain-text"))
                            .unwrap()
                            .to_string(),
                        long_url
                    );
                    pasteboard.clearContents();
                    assert_chooser_scroll(delegate, chooser, &long_url);
                    println!(
                        "Native smoke test passed: pre-launch and warm URL callbacks, settings, chooser layout, stable selection, rule prompts, failure/retry, queue, cancellation, decoded Safe Links preview and copy, long-URL wrapping and bounded window geometry. Snapshots: target/native-chooser.png, target/native-settings.png and target/native-long-url.png"
                    );
                });
                std::process::exit(0);
            })
        });
        let _token = unsafe {
            objc2_foundation::NSNotificationCenter::defaultCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(NSApplicationDidFinishLaunchingNotification),
                    None,
                    None,
                    &observer,
                )
        };
        run();
    }

    fn check_cell_reuse(delegate: &Delegate, table: &NSTableView) {
        let views: Vec<_> = (0..table.numberOfRows())
            .filter_map(|row| table.viewAtColumn_row_makeIfNecessary(1, row, true))
            .map(|view| (view.constraints().len(), view))
            .collect();
        if views.is_empty() {
            return;
        }
        delegate.update_settings(0);
        table
            .window()
            .unwrap()
            .contentView()
            .unwrap()
            .layoutSubtreeIfNeeded();
        let mut reused = false;
        for row in 0..table.numberOfRows() {
            let browser = delegate.ivars().app.settings_browser(row as usize).unwrap();
            if let Some(view) = table.viewAtColumn_row_makeIfNecessary(1, row, true) {
                if let Some((count, _)) = views.iter().find(|(_, old)| **old == *view) {
                    reused = true;
                    assert_eq!(view.constraints().len(), *count);
                }
                let cell = view.downcast::<NSTableCellView>().unwrap();
                assert_eq!(
                    unsafe { cell.textField() }
                        .unwrap()
                        .stringValue()
                        .to_string(),
                    browser.name
                );
                assert_eq!(cell.toolTip().unwrap().to_string(), browser.path);
                assert_eq!(cell.subviews().len(), 2);
                assert_eq!(cell.identifier().as_deref(), Some(ns_string!("browser")));
            }
            if let Some(view) = table.viewAtColumn_row_makeIfNecessary(0, row, true) {
                let toggle = view
                    .subviews()
                    .objectAtIndex(0)
                    .downcast::<NSButton>()
                    .unwrap();
                assert_eq!(toggle.tag(), row);
                assert_eq!(
                    toggle.state() == NSControlStateValueOn,
                    !browsers::exclusions().contains(&browser.id)
                );
                assert!(
                    NSAccessibility::accessibilityLabel(&*toggle)
                        .unwrap()
                        .to_string()
                        .contains(&browser.name)
                );
            }
        }
        assert!(reused, "settings refresh must reuse native browser cells");
    }

    fn check_rule_scrollbar(settings: &ui::Settings) {
        let content = settings.window.contentView().unwrap();
        content.layoutSubtreeIfNeeded();
        let table = &settings.rules_table;
        let scroll = table.enclosingScrollView().unwrap();
        let scroller = scroll.verticalScroller().unwrap();
        let popup = table
            .viewAtColumn_row_makeIfNecessary(1, 0, true)
            .unwrap()
            .subviews()
            .objectAtIndex(0);
        let frame = popup.convertRect_toView(popup.bounds(), Some(&scroll));
        assert!(table.frame().size.height > scroll.contentSize().height);
        assert!(!scroller.isHidden());
        assert!(
            frame.origin.x + frame.size.width <= scroller.frame().origin.x,
            "rule dropdown {frame:?} overlaps scrollbar {:?}",
            scroller.frame()
        );
        snapshot(&content, ns_string!("target/native-rules-settings.png"));
    }

    fn snapshot(view: &NSView, path: &objc2_foundation::NSString) {
        view.layoutSubtreeIfNeeded();
        view.window().unwrap().displayIfNeeded();
        let bitmap = view
            .bitmapImageRepForCachingDisplayInRect(view.bounds())
            .unwrap();
        view.cacheDisplayInRect_toBitmapImageRep(view.bounds(), &bitmap);
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &objc2_foundation::NSDictionary::new(),
            )
        }
        .unwrap();
        assert!(png.writeToFile_atomically(path, true));
    }
}

fn main() {
    objc2::rc::autoreleasepool(|_| delegate::smoke_test());
}
