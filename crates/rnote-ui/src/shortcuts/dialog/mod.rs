mod capture;

use super::bindings::OVERRIDES;
use super::registry::{Accel, Gesture, Key, SHORTCUTS, Section, Shortcut};
use crate::boxed::ShortcutAccelsBoxed;
use crate::{RnAppWindow, config};
use adw::{prelude::*, subclass::prelude::*};
use gettextrs::gettext;
use gtk4::{Builder, CompositeTemplate, TemplateChild, glib, glib::clone};
use std::cell::RefCell;

use capture::RnShortcutCaptureDialog;

mod imp {
    use super::*;

    #[derive(Default, CompositeTemplate)]
    #[template(resource = "/com/github/flxzt/rnote/ui/shortcuts/shortcuts.ui")]
    pub(crate) struct RnShortcutsDialog {
        pub(super) groups: RefCell<Vec<GroupUi>>,
        #[template_child]
        pub(crate) search: TemplateChild<gtk4::SearchEntry>,
        #[template_child]
        pub(crate) content: TemplateChild<gtk4::Box>,
        #[template_child]
        pub(crate) empty: TemplateChild<adw::StatusPage>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RnShortcutsDialog {
        const NAME: &'static str = "RnShortcutsDialog";
        type Type = super::RnShortcutsDialog;
        type ParentType = adw::Dialog;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for RnShortcutsDialog {
        fn constructed(&self) {
            self.parent_constructed();
        }

        fn dispose(&self) {
            self.dispose_template();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RnShortcutsDialog {}
    impl AdwDialogImpl for RnShortcutsDialog {}
}

glib::wrapper! {
    pub(crate) struct RnShortcutsDialog(ObjectSubclass<imp::RnShortcutsDialog>)
        @extends adw::Dialog, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

pub(crate) fn open(appwindow: &RnAppWindow) {
    let dialog: RnShortcutsDialog = glib::Object::new();
    dialog.init(appwindow);
    dialog.present(Some(appwindow));
}

impl RnShortcutsDialog {
    fn init(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();

        let mut groups = Vec::new();
        for section in Section::ALL {
            let group: adw::PreferencesGroup = rows_ui().object("group").unwrap();
            group.set_title(&section.title());
            let mut rows = Vec::new();
            for shortcut in SHORTCUTS
                .iter()
                .filter(|shortcut| shortcut.section() == section && shortcut.visible())
            {
                let row = match shortcut {
                    Shortcut::Key(key) => RowUi::key(key),
                    Shortcut::Gesture(gesture) => RowUi::gesture(gesture),
                };
                group.add(&row.row);
                rows.push(row);
            }
            if rows.is_empty() {
                continue;
            }
            imp.content.append(&group);
            groups.push(GroupUi { group, rows });
        }
        *imp.groups.borrow_mut() = groups;

        imp.search.connect_search_changed(clone!(
            #[weak(rename_to=window)]
            self,
            move |_| window.filter()
        ));
        imp.search.connect_stop_search(clone!(
            #[weak(rename_to=window)]
            self,
            move |search| {
                if search.text().is_empty() {
                    window.close();
                } else {
                    search.set_text("");
                }
            }
        ));

        for row in imp.groups.borrow().iter().flat_map(|group| &group.rows) {
            let Some(id) = row.id else { continue };
            let title = row.row.title().to_string();

            row.row.connect_activated(clone!(
                #[weak(rename_to=window)]
                self,
                #[weak(rename_to=appwindow)]
                appwindow,
                move |_| {
                    let dialog = RnShortcutCaptureDialog::new(&title, id);
                    dialog.connect_local(
                        "shortcut-set",
                        false,
                        clone!(
                            #[weak(rename_to=window)]
                            window,
                            #[weak(rename_to=appwindow)]
                            appwindow,
                            #[upgrade_or]
                            None,
                            move |values| {
                                let ShortcutAccelsBoxed(accels) =
                                    values[1].get::<ShortcutAccelsBoxed>().unwrap();
                                OVERRIDES.set(&appwindow.app(), id, &accels);
                                window.refresh();
                                None
                            }
                        ),
                    );
                    dialog.present(Some(&window));
                    dialog.grab_focus();
                }
            ));

            if let Some(reset_button) = row.reset.as_ref() {
                reset_button.connect_clicked(clone!(
                    #[weak(rename_to=window)]
                    self,
                    #[weak(rename_to=appwindow)]
                    appwindow,
                    move |_| {
                        OVERRIDES.reset(&appwindow.app(), id);
                        window.refresh();
                    }
                ));
            }
        }

        self.refresh();
    }

    fn refresh(&self) {
        {
            let mut groups = self.imp().groups.borrow_mut();
            for group in groups.iter_mut() {
                for row in &mut group.rows {
                    let (Some(id), Some(bindings)) = (row.id, row.bindings.as_ref()) else {
                        continue;
                    };

                    let current = OVERRIDES.accels(id);
                    while let Some(child) = bindings.first_child() {
                        bindings.remove(&child);
                    }
                    // Show the first accelerator and summarize the rest as "+N"
                    match current.split_first() {
                        Some((first, rest)) => {
                            bindings.append(&keycap(&first.to_string()));
                            if !rest.is_empty() {
                                bindings.append(&more_label(rest.len()));
                            }
                        }
                        None => bindings.append(&keycap("")),
                    }

                    let labels: Vec<String> = current.iter().map(|accel| accel.label()).collect();
                    row.search_text = format!("{} {}", row.search_base, labels.join(" "))
                        .trim()
                        .to_lowercase();

                    if let Some(reset_button) = row.reset.as_ref() {
                        reset_button.set_visible(OVERRIDES.is_overridden(id));
                    }
                }
            }
        }
        self.filter();
    }

    fn filter(&self) {
        let imp = self.imp();
        let groups = imp.groups.borrow();
        let query = imp.search.text().to_lowercase();
        let mut total = 0;

        for group in groups.iter() {
            let mut visible = 0;
            for row in &group.rows {
                let matches = query.is_empty() || row.search_text.contains(&query);
                row.row.set_visible(matches);
                if matches {
                    visible += 1;
                }
            }
            group.group.set_visible(visible > 0);
            total += visible;
        }
        imp.empty.set_visible(total == 0);
    }
}

fn rows_ui() -> Builder {
    Builder::from_resource((String::from(config::APP_IDPATH) + "ui/shortcuts/rows.ui").as_str())
}

struct GroupUi {
    group: adw::PreferencesGroup,
    rows: Vec<RowUi>,
}

struct RowUi {
    /// `None` for display only entries
    id: Option<&'static str>,
    row: adw::ActionRow,
    bindings: Option<gtk4::Box>,
    reset: Option<gtk4::Button>,
    /// Lowercased title and hint without accelerators
    search_base: String,
    /// Base search text plus current accelerators, used for filtering
    search_text: String,
}

impl RowUi {
    fn key(key: &Key) -> Self {
        let builder = rows_ui();
        let row: adw::ActionRow = builder.object("key_row").unwrap();
        row.set_title(&key.title);
        if let Some(hint) = &key.hint {
            row.set_subtitle(hint);
        }
        let bindings: gtk4::Box = builder.object("key_row_bindings").unwrap();
        let reset: gtk4::Button = builder.object("key_row_reset").unwrap();
        let search_base = search_text(&key.title, key.hint.as_deref());

        Self {
            id: Some(key.id),
            row,
            bindings: Some(bindings),
            reset: Some(reset),
            search_text: search_base.clone(),
            search_base,
        }
    }

    /// A display only entry with modifier chip and pictogram
    fn gesture(gesture: &Gesture) -> Self {
        let builder = rows_ui();
        let row: adw::ActionRow = builder.object("gesture_row").unwrap();
        row.set_title(&gesture.title);
        if let Some(hint) = &gesture.hint {
            row.set_subtitle(hint);
        }
        let trigger: gtk4::Box = builder.object("gesture_row_trigger").unwrap();

        if let Some(modifiers) = gesture.modifiers {
            trigger.append(&keycap(modifiers));
        }
        let pictogram = gtk4::Image::from_icon_name(gesture.icon);
        pictogram.set_pixel_size(40);
        trigger.append(&pictogram);

        let mut search_base = search_text(&gesture.title, gesture.hint.as_deref());
        if let Some(modifiers) = gesture.modifiers {
            let modifier_label = match Accel::parse(modifiers) {
                Some(accel) => accel.label(),
                None => modifiers.to_string(),
            };
            search_base.push(' ');
            search_base.push_str(&modifier_label.to_lowercase());
        }

        Self {
            id: None,
            row,
            bindings: None,
            reset: None,
            search_text: search_base.clone(),
            search_base,
        }
    }
}

fn keycap(accel: &str) -> adw::ShortcutLabel {
    let chip = adw::ShortcutLabel::new(accel);
    chip.set_disabled_text(&gettext("Disabled"));
    chip.set_valign(gtk4::Align::Center);
    chip
}

fn more_label(count: usize) -> gtk4::Label {
    gtk4::Label::builder()
        .label(format!("+{count}"))
        .css_classes(["dim-label"])
        .valign(gtk4::Align::Center)
        .build()
}

fn search_text(title: &str, extra: Option<&str>) -> String {
    match extra {
        Some(extra) if !extra.is_empty() => format!("{title} {extra}").to_lowercase(),
        _ => title.to_lowercase(),
    }
}
