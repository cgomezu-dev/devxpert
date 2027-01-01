use super::*;
use egui::{Align, Key, Layout, Margin, Modifiers};

const MUTED: Color32 = Color32::from_rgb(164, 175, 197);
const INK: Color32 = Color32::from_rgb(232, 236, 244);
const SURFACE: Color32 = Color32::from_rgb(30, 35, 48);

fn copy(ui: &mut egui::Ui, text: &str) {
    if ui
        .add(egui::Button::new(RichText::new("Copiar").small().color(MUTED)).frame(false))
        .clicked()
    {
        ui.ctx().copy_text(text.to_owned());
    }
}

fn answer(ui: &mut egui::Ui, text: &str) {
    for (i, part) in text.split("```").enumerate() {
        if part.is_empty() {
            continue;
        }
        if i % 2 == 1 {
            let (lang, code) = part.split_once('\n').unwrap_or(("Código", part));
            egui::Frame::none()
                .rounding(10.)
                .fill(Color32::from_rgb(12, 15, 22))
                .inner_margin(12.)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.small(lang);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| copy(ui, code));
                    });
                    ui.separator();
                    egui::ScrollArea::horizontal().id_salt(i).show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(code.trim_end()).monospace().color(INK))
                                .extend()
                                .selectable(true),
                        );
                    });
                });
        } else {
            let mut job = egui::text::LayoutJob::default();
            for (n, section) in part.trim().split("**").enumerate() {
                for (j, run) in section.split('`').enumerate() {
                    let mono = j % 2 == 1;
                    let mut fmt = egui::TextFormat::simple(
                        if mono {
                            egui::FontId::monospace(14.)
                        } else {
                            egui::FontId::proportional(14.)
                        },
                        if mono {
                            Color32::from_rgb(189, 201, 255)
                        } else if n % 2 == 1 {
                            Color32::WHITE
                        } else {
                            INK
                        },
                    );
                    fmt.line_height = Some(19.);
                    if mono {
                        fmt.background = SURFACE
                    }
                    if n % 2 == 1 {
                        fmt.extra_letter_spacing = 0.55
                    }
                    job.append(run, 0., fmt);
                }
            }
            ui.add(egui::Label::new(job).wrap().selectable(true));
        }
    }
}

impl AgentTeamApp {
    fn quote(&self, index: usize) -> String {
        let m = &self.chat[index];
        let tag = m.task_id.map(|id| format!(" · #{id}")).unwrap_or_default();
        format!(
            "{}{tag}    {}",
            m.author,
            m.text
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(96)
                .collect::<String>()
        )
    }

    pub(super) fn conversation_panel(&mut self, ui: &mut egui::Ui) {
        let pad = ((ui.available_width() - 780.) * 0.5).max(0.);
        let input_id = egui::Id::new("chat-input");
        let mut send = false;
        let mut reply = None;
        let mut recovery_action: Option<(u32, RecoveryChoice, Option<String>)> = None;
        let mut recovery_instruction = self.recovery_instruction.clone();
        egui::TopBottomPanel::bottom("composer")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(Margin::symmetric(pad, 6.)))
            .show_inside(ui, |ui| {
                let focused = ui.memory(|m| m.has_focus(input_id));
                egui::Frame::none()
                    .rounding(19.)
                    .fill(SURFACE)
                    .stroke(Stroke::new(
                        1_f32,
                        if focused {
                            Color32::from_rgb(121, 111, 180)
                        } else {
                            Color32::from_rgb(59, 67, 87)
                        },
                    ))
                    .inner_margin(Margin::symmetric(12., 9.))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(i) = self.replying {
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("×")
                                    .on_hover_text("Cancelar respuesta")
                                    .clicked()
                                {
                                    self.replying = None
                                }
                                ui.add(
                                    egui::Label::new(RichText::new(self.quote(i)).color(MUTED))
                                        .truncate(),
                                );
                            });
                            ui.separator();
                        }
                        let enter = focused
                            && ui.input_mut(|i| {
                                !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::Enter)
                            });
                        egui::ScrollArea::vertical()
                            .id_salt("draft")
                            .max_height(116.)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.input)
                                        .id(input_id)
                                        .frame(false)
                                        .font(egui::FontId::proportional(14.))
                                        .desired_rows(1)
                                        .desired_width(f32::INFINITY)
                                        .hint_text(
                                            "Escribe al equipo o menciona a un agente con @",
                                        ),
                                );
                            });
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            ui.menu_button("@ Agente", |ui| {
                                for role in Role::ALL {
                                    if ui.button(role.name()).clicked() {
                                        ui.close_menu();
                                        self.mention(role, ui);
                                    }
                                }
                            });
                            ui.small("Shift + Enter · nueva línea");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let enabled =
                                    self.pending.is_none() && !self.input.trim().is_empty();
                                let button = egui::Button::new(
                                    RichText::new("Enviar")
                                        .strong()
                                        .color(Color32::from_rgb(24, 20, 42)),
                                )
                                .fill(Color32::from_rgb(197, 182, 255))
                                .rounding(16.)
                                .min_size(egui::vec2(68., 27.));
                                send =
                                    ui.add_enabled(enabled, button).clicked() || (enabled && enter);
                            });
                        });
                        if self.codex && !self.input.trim().is_empty() {
                            if let Ok(mut roles) = orchestration::mentions(&self.input) {
                                if roles.is_empty() {
                                    roles.push(Role::Lead)
                                }
                                use crate::codex::Model;
                                ui.horizontal_wrapped(|ui| {
                                    ui.small(format!(
                                        "Codex × {} · ejecución y QA adicionales",
                                        roles.len()
                                    ));
                                    for role in roles {
                                        ui.push_id(role.tag(), |ui| {
                                            let model = &mut self.models[role as usize];
                                            let recommended = Model::suggested(role, &self.input);
                                            ui.small(format!("@{}", role.tag()));
                                            match recommended {
                                                Model::Luna => {
                                                    ui.selectable_value(
                                                        model,
                                                        Model::Luna,
                                                        "6 Luna",
                                                    );
                                                    ui.small("← Recomendada · menor consumo");
                                                    ui.selectable_value(
                                                        model,
                                                        Model::Sol,
                                                        "6.2 Sol",
                                                    );
                                                }
                                                Model::Sol => {
                                                    ui.selectable_value(
                                                        model,
                                                        Model::Sol,
                                                        "6.2 Sol",
                                                    );
                                                    ui.small("← Recomendada · mayor consumo");
                                                    ui.selectable_value(
                                                        model,
                                                        Model::Luna,
                                                        "6 Luna",
                                                    );
                                                }
                                            }
                                        });
                                    }
                                });
                            }
                        }
                    });
            });
        if send {
            self.send_message();
            ui.memory_mut(|m| m.request_focus(input_id));
        }
        egui::Frame::none()
            .inner_margin(Margin::symmetric(pad, 0.))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.epic_picker(ui);
                ui.add_space(8.);
                ui.separator();
            });
        egui::ScrollArea::vertical()
            .id_salt("chat")
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                egui::Frame::none()
                    .inner_margin(Margin::symmetric(pad + 5., 10.))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (index, m) in self.chat.iter().enumerate() {
                            ui.push_id(index, |ui| {
                                if m.is_user {
                                    let limit = ui.available_width() * 0.78;
                                    let width = if m.reply_to.is_some() {
                                        limit
                                    } else {
                                        ui.painter()
                                            .layout(
                                                m.text.clone(),
                                                egui::FontId::proportional(14.),
                                                INK,
                                                limit,
                                            )
                                            .size()
                                            .x
                                            .ceil()
                                            .min(limit)
                                    };
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(ui.available_width(), 0.),
                                        Layout::right_to_left(Align::Min),
                                        |ui| {
                                            egui::Frame::none()
                                                .rounding(12.)
                                                .inner_margin(Margin::symmetric(11., 7.))
                                                .fill(Color32::from_rgb(44, 50, 69))
                                                .show(ui, |ui| {
                                                    ui.set_max_width(width);
                                                    ui.with_layout(
                                                        Layout::top_down(Align::Min),
                                                        |ui| {
                                                            if let Some(i) = m.reply_to {
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(
                                                                            self.quote(i),
                                                                        )
                                                                        .small()
                                                                        .color(MUTED),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                                ui.separator();
                                                            }
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(&m.text)
                                                                        .size(14.)
                                                                        .color(INK),
                                                                )
                                                                .wrap()
                                                                .selectable(true),
                                                            );
                                                        },
                                                    );
                                                });
                                        },
                                    );
                                } else {
                                    let color = self.agent_color(m.author);
                                    ui.horizontal(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(
                                            egui::vec2(20., 20.),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(
                                            rect.center(),
                                            10.,
                                            color.gamma_multiply(0.25),
                                        );
                                        ui.painter().text(
                                            rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            m.author.chars().next().unwrap_or('D'),
                                            egui::FontId::proportional(14.),
                                            color,
                                        );
                                        ui.label(RichText::new(m.author).strong().color(color));
                                        if let Some(id) = m.task_id {
                                            ui.small(format!("#{id}"));
                                        }
                                    });
                                    ui.add_space(4.);
                                    answer(ui, &m.text);
                                }
                                let layout = if m.is_user {
                                    Layout::right_to_left(Align::Center)
                                } else {
                                    Layout::left_to_right(Align::Center)
                                };
                                ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), 20.),
                                    layout,
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Responder").small().color(MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            reply = Some(index);
                                            ui.memory_mut(|mem| mem.request_focus(input_id));
                                        }
                                        copy(ui, &m.text);
                                    },
                                );
                                if m.recovery_card {
                                    if let Some(task_id) = m.task_id {
                                        egui::Frame::group(ui.style())
                                            .fill(Color32::from_rgb(36, 42, 56))
                                            .rounding(10.)
                                            .inner_margin(10.)
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Resolver tarea #{task_id}"
                                                    ))
                                                    .strong()
                                                    .color(INK),
                                                );
                                                ui.label(
                                                    RichText::new(
                                                        "Propuestas del equipo con el contexto de esta tarea. Elige una o escribe otra instrucción.",
                                                    )
                                                    .small()
                                                    .color(MUTED),
                                                );
                                                ui.add_space(5.);
                                                let enabled = self.codex
                                                    && !self.read_only
                                                    && self.pending.is_none();
                                                if let Some(plan) = &m.recovery_suggestions {
                                                    for (label, instruction) in [
                                                        ("✅ Recomendada", &plan.recommended),
                                                        ("Alternativa 1", &plan.alternatives[0]),
                                                        ("Alternativa 2", &plan.alternatives[1]),
                                                    ] {
                                                        ui.horizontal(|ui| {
                                                            ui.vertical(|ui| {
                                                                ui.label(
                                                                    RichText::new(label)
                                                                        .small()
                                                                        .strong()
                                                                        .color(if label.starts_with('✅') {
                                                                            Color32::from_rgb(69, 195, 145)
                                                                        } else {
                                                                            MUTED
                                                                        }),
                                                                );
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        RichText::new(instruction)
                                                                            .small()
                                                                            .color(INK),
                                                                    )
                                                                    .wrap(),
                                                                );
                                                            });
                                                            if ui
                                                                .add_enabled(
                                                                    enabled,
                                                                    egui::Button::new("Elegir"),
                                                                )
                                                                .clicked()
                                                            {
                                                                recovery_action = Some((
                                                                    task_id,
                                                                    RecoveryChoice::ResumeAgent,
                                                                    Some(instruction.clone()),
                                                                ));
                                                            }
                                                        });
                                                    }
                                                } else {
                                                    ui.small(
                                                        "La IA no generó opciones estructuradas. Puedes escribir una instrucción abajo o pedir al Lead que proponga pasos concretos.",
                                                    );
                                                }
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut recovery_instruction,
                                                        )
                                                        .desired_width(ui.available_width() - 90.)
                                                        .hint_text(
                                                            "Otra instrucción para resolver esta tarea…",
                                                        ),
                                                    );
                                                    let enabled = self.codex
                                                        && !self.read_only
                                                        && self.pending.is_none()
                                                        && !recovery_instruction.trim().is_empty();
                                                    if ui
                                                        .add_enabled(
                                                            enabled,
                                                            egui::Button::new("Enviar instrucción"),
                                                        )
                                                        .clicked()
                                                    {
                                                        recovery_action = Some((
                                                            task_id,
                                                            RecoveryChoice::ResumeAgent,
                                                            Some(recovery_instruction.clone()),
                                                        ));
                                                    }
                                                });
                                                if !self.codex || self.read_only {
                                                    ui.small(
                                                        "Activa Codex y la edición del workspace para ejecutar una opción.",
                                                    );
                                                }
                                            });
                                    }
                                }
                                ui.add_space(8.);
                            });
                        }
                        if self.pending.is_some() {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    self.running
                                        .map(|id| format!("Trabajando en #{id}…"))
                                        .unwrap_or_else(|| "Preparando respuesta…".into()),
                                );
                            });
                        }
                    });
            });
        if reply.is_some() {
            self.replying = reply;
        }
        self.recovery_instruction = recovery_instruction;
        if let Some((task_id, choice, instruction)) = recovery_action {
            match choice {
                RecoveryChoice::RerunQa => self.run_qa_check(task_id),
                RecoveryChoice::ResumeAgent => {
                    if let Some(instruction) = instruction.filter(|text| !text.trim().is_empty()) {
                        self.recovery = Some((task_id, RecoveryChoice::ResumeAgent));
                        self.unblock_with_instruction(task_id, &instruction);
                    } else {
                        self.unblock_and_execute(task_id);
                    }
                    self.recovery_instruction.clear();
                }
                RecoveryChoice::AttachEvidence => self.run_qa_check(task_id),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bubble_fits_message() {
        let mut app = AgentTeamApp::demo();
        let ctx = egui::Context::default();
        app.chat.push(ChatMessage {
            is_user: true,
            text: "@backend como va la tarea 110".into(),
            ..Default::default()
        });
        for width in [1100., 1500.] {
            for multiline in [false, true] {
                let msg = app.chat.last_mut().unwrap();
                msg.text = "@backend como va la tarea 110".repeat(if multiline { 8 } else { 1 });
                msg.reply_to = multiline.then_some(1);
                let render = |app: &mut AgentTeamApp| {
                    ctx.run(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, 900.),
                            )),
                            ..Default::default()
                        },
                        |ctx| app.render(ctx),
                    )
                };
                let _ = render(&mut app);
                let frame = render(&mut app);
                let rect = frame
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Rect(r) if r.fill == Color32::from_rgb(44, 50, 69) => {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                eprintln!("{width} {multiline} {:?}", rect.size());
                if multiline {
                    assert!(rect.height() > 50. && rect.height() < 215.);
                } else {
                    assert!(rect.height() < 40. && rect.width() < 300.);
                }
            }
        }
    }
}
