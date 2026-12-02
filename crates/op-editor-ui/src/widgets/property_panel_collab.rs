//! Exhaustive collaboration policy projection for PropertyPanel actions.
//!
//! Text-field commits are classified separately through
//! `PropertyFocus::collab_document_mutation`. Keeping this button-action
//! match exhaustive makes every new panel action choose its collaboration
//! semantics before it can compile.

use crate::widgets::PropertyPanelAction;

pub fn collab_gate_action(action: &PropertyPanelAction) -> op_editor_core::CollabGateAction {
    use op_editor_core::{
        CollabDocumentMutation as D, CollabGateAction as G, CollabNodeField as F,
        CollabUnsupportedFeature as U,
    };
    use PropertyPanelAction as A;

    match action {
        A::Scale(super::property_panel::scale::ScaleAction::Preset(_)) => {
            G::Document(D::Unsupported(U::UnsupportedNodeProperty))
        }
        A::Scale(_) => G::LocalUi,
        A::Shape(action) => {
            use super::property_panel::shape::ShapeAction as S;
            match action {
                S::Toggle(_) => G::LocalUi,
                S::Align(_) => G::Document(D::NodePropertyBatch),
                S::RotateRight => G::Document(D::NodeProperty(F::Rotation)),
                S::NoteColor(_) => G::Document(D::NodeProperty(F::Fill)),
                S::SetStroke(_) => G::Document(D::NodeProperty(F::Stroke)),
                S::ToggleVisibility => G::Document(D::Unsupported(U::VisibilityAndLocking)),
                S::FlipX | S::FlipY => G::Document(D::Unsupported(U::UnsupportedNodeProperty)),
            }
        }
        A::SetFlexLayout(_) => G::Document(D::NodeProperty(F::Layout)),
        A::ToggleSizeFillWidth | A::ToggleSizeHugWidth => G::Document(D::NodeProperty(F::Width)),
        A::ToggleSizeFillHeight | A::ToggleSizeHugHeight => G::Document(D::NodeProperty(F::Height)),
        A::ToggleSizeClipContent => G::Document(D::NodeProperty(F::ClipContent)),
        A::SetLayoutAlign(_) => G::Document(D::NodeProperty(F::AlignItems)),
        A::SetLayoutJustify(_) => G::Document(D::NodeProperty(F::JustifyContent)),
        A::SetLayoutAlignment { .. } => G::Document(D::NodePropertyBatch),
        A::SetPaddingMode(_) => G::Document(D::NodeProperty(F::Padding)),
        A::SetStrokeMode(_) | A::PathStroke(_) => G::Document(D::NodeProperty(F::Stroke)),

        A::ComponentVariant(super::property_panel_variants::VariantAction::CyclePreviewTheme(
            _,
        )) => G::LocalUi,
        A::CreateComponent
        | A::ComponentVariant(_)
        | A::DetachComponent
        | A::DetachInstance
        | A::SetInstanceComponent(_) => G::Document(D::Unsupported(U::Components)),
        A::SetNodeBlendMode(_)
        | A::SetNodeMaskType(_)
        | A::SetFillBlendMode { .. }
        | A::SetFillRule(_)
        | A::SetFillType { .. }
        | A::SetShaderSource { .. }
        | A::AddFill
        | A::RemoveFill(_)
        | A::MoveFill { .. }
        | A::AddGradientStop
        | A::RemoveGradientStop(_)
        | A::ToggleWidgetChecked(_)
        | A::MarkPrototypeScreen
        | A::EditInteraction(_)
        | A::EditMotion(_) => G::Document(D::Unsupported(U::UnsupportedNodeProperty)),
        A::BindColorVariable { .. } | A::UnbindColorVariable(_) => {
            G::Document(D::Unsupported(U::VariablesThemes))
        }
        A::AddEffect(_)
        | A::SetShaderEffectSource { .. }
        | A::SetShaderEffectTextureMode { .. }
        | A::ImportShaderEffectFile(_)
        | A::SelectShaderEffectSample { .. }
        | A::SetAsciiMotionSource(_)
        | A::SetEffectVisible(_, _)
        | A::RemoveEffect(_)
        | A::MoveEffect { .. }
        | A::AdjustEffectParam { .. } => G::Document(D::Unsupported(U::Effects)),
        A::SetImageFillMode(_)
        | A::PickFillImage
        | A::ImportShaderEffectImage { .. }
        | A::SetImageAdjustment { .. }
        | A::ResetImageAdjustments
        | A::MatchImageAspectRatio
        | A::SelectImageSearchResult(_)
        | A::ApplyGeneratedImage
        | A::RelinkImage => G::Document(D::Unsupported(U::ExternalAssets)),
        A::AddVideo
        | A::RemoveVideo
        | A::ToggleVideoAutoplay
        | A::ToggleVideoLoop
        | A::ToggleVideoMuted
        | A::ToggleVideoHoldLastFrame
        | A::ToggleVideoClickToReplay
        | A::ToggleGeneratorParam(_)
        | A::RegenerateGenerator
        | A::DetachGenerator => G::Document(D::Unsupported(U::UnsupportedNodeProperty)),
        A::ClearPageBackground => G::Document(D::Unsupported(U::PageBackground)),
        A::SetTextAlign(_)
        | A::SetTextVerticalAlign(_)
        | A::SetTextGrowth(_)
        | A::SetFontFamilyIndex(_)
        | A::SetFontWeight(_) => G::Document(D::Unsupported(U::Typography)),

        A::SetPropertyTab(_)
        | A::ToggleCornerExpand
        | A::ToggleCompositingPicker(_)
        | A::GoToComponent
        | A::ToggleInstanceComponentPicker
        | A::ToggleFillTypePicker(_)
        | A::TogglePrimaryLinearGradient
        | A::OpenShaderSourcePicker(_)
        | A::OpenColorPicker(_)
        | A::OpenFillColorPicker(_)
        | A::ToggleColorVariablePicker(_)
        | A::ToggleExportScalePicker
        | A::ToggleExportFormatPicker
        | A::SetExportScale(_)
        | A::SetExportFormat(_)
        | A::ExportImageNow
        | A::ToggleEffectAddPicker
        | A::OpenInnerShadow(_)
        | A::FocusShaderEffectSource(_)
        | A::FocusShaderEffectParameter { .. }
        | A::OpenShaderEffectGallery(_)
        | A::OpenAsciiMotionPane(_)
        | A::CloseAsciiMotionPane
        | A::FocusEffectParam { .. }
        | A::OpenEffectColorPicker(_)
        | A::ToggleImageFillPopover
        | A::CloseImageFillPopover
        | A::OpenSelectedIconPicker
        | A::ToggleFontFamilyPicker
        | A::ImportFont
        | A::RemoveImportedFont(_)
        | A::ToggleImageSearchPopover
        | A::ToggleImageGeneratePopover
        | A::RunImageSearch
        | A::RunImageGenerate
        | A::RetryImageGenerate
        | A::OpenImageGenSettings
        | A::ToggleFontWeightPicker
        | A::TogglePaddingModePopover
        | A::ToggleStrokeModePopover
        | A::ToggleInteractionMenu(_)
        | A::ToggleMotionRow(_)
        | A::LeaveMotionKeyframe
        | A::CloseInteractionMenu
        | A::OpenBrowserImport
        | A::Codegen(_) => G::LocalUi,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::{
        CollabDocumentMutation as D, CollabGateAction as G, CollabNodeField as F,
        CollabUnsupportedFeature as U,
    };

    #[test]
    fn classifies_allowed_unsupported_and_local_actions() {
        assert_eq!(
            collab_gate_action(&PropertyPanelAction::ToggleSizeClipContent),
            G::Document(D::NodeProperty(F::ClipContent))
        );
        assert_eq!(
            collab_gate_action(&PropertyPanelAction::ClearPageBackground),
            G::Document(D::Unsupported(U::PageBackground))
        );
        assert_eq!(
            collab_gate_action(&PropertyPanelAction::ToggleCornerExpand),
            G::LocalUi
        );
    }
}
