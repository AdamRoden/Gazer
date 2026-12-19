#include "assist/ComposeCommands.h"

#include "app/CommandRegistry.h"
#include "app/ComposeUi.h"

namespace gazer {

void registerComposeCommands(CommandRegistry& commands, ComposeUi& compose)
{
    commands.registerBuiltin(QStringLiteral("compose.open"),
                             [&compose](QString* error) { return compose.openCompose(error); });
    commands.registerBuiltin(QStringLiteral("compose.speak"),
                             [&compose](QString* error) { return compose.speakOrStop(error); });
    commands.registerBuiltin(QStringLiteral("compose.stop"), [&compose](QString*) {
        compose.stopSpeech();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.clear"), [&compose](QString*) {
        compose.clear();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.undo"), [&compose](QString*) {
        compose.undo();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.redo"), [&compose](QString*) {
        compose.redo();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.backspace"), [&compose](QString*) {
        compose.backspace();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.deleteWord"), [&compose](QString*) {
        compose.deleteWord();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.openVoices"),
                             [&compose](QString* error) { return compose.openVoices(error); });
    commands.registerBuiltin(QStringLiteral("compose.openHistory"),
                             [&compose](QString* error) { return compose.openHistory(error); });
    commands.registerBuiltin(QStringLiteral("compose.clearSearch"), [&compose](QString*) {
        compose.clearSearch();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.selectAll"), [&compose](QString*) {
        compose.selectAll();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.deselect"), [&compose](QString*) {
        compose.deselect();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.cut"), [&compose](QString*) {
        compose.cut();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.copy"), [&compose](QString*) {
        compose.copy();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.paste"), [&compose](QString*) {
        compose.paste();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.clearStyle"), [&compose](QString*) {
        compose.clearStyle();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.exportBoard"),
                             [&compose](QString* error) { return compose.exportBoard(error); });
    commands.registerBuiltin(QStringLiteral("compose.openFiles"),
                             [&compose](QString* error) { return compose.openFiles(error); });
    commands.registerBuiltin(QStringLiteral("compose.browserUp"),
                             [&compose](QString* error) { return compose.browserUp(error); });
    commands.registerBuiltin(QStringLiteral("compose.browserPrev"),
                             [&compose](QString* error) { return compose.browserPrev(error); });
    commands.registerBuiltin(QStringLiteral("compose.browserForward"),
                             [&compose](QString* error) { return compose.browserForward(error); });
    commands.registerBuiltin(QStringLiteral("compose.browserSave"),
                             [&compose](QString* error) { return compose.browserSave(error); });
    commands.registerBuiltin(QStringLiteral("compose.fileYes"),
                             [&compose](QString* error) { return compose.confirmFileYes(error); });
    commands.registerBuiltin(QStringLiteral("compose.fileNo"), [&compose](QString*) {
        compose.confirmFileNo();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.browserBack"), [&compose](QString*) {
        compose.browserBack();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.importChoose"),
                             [&compose](QString* error) { return compose.importChoose(error); });
    commands.registerBuiltin(QStringLiteral("compose.importMerge"),
                             [&compose](QString* error) { return compose.importMerge(error); });
    commands.registerBuiltin(QStringLiteral("compose.importReplace"),
                             [&compose](QString* error) { return compose.importReplace(error); });
    commands.registerBuiltin(QStringLiteral("compose.importFile"),
                             [&compose](QString* error) { return compose.importChoose(error); });
    commands.registerBuiltin(QStringLiteral("compose.exportFile"),
                             [&compose](QString* error) { return compose.exportBoard(error); });
    commands.registerBuiltin(QStringLiteral("compose.saveName"),
                             [&compose](QString* error) { return compose.saveNameEdit(error); });
    commands.registerBuiltin(QStringLiteral("compose.exportPhrase"),
                             [&compose](QString* error) { return compose.exportPhraseAudio(error); });
    commands.registerBuiltin(QStringLiteral("compose.exportTopic"),
                             [&compose](QString* error) { return compose.exportTopic(error); });
    commands.registerBuiltin(QStringLiteral("compose.cancelName"), [&compose](QString*) {
        compose.cancelNameEdit();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.deleteName"),
                             [&compose](QString* error) { return compose.deleteNameEdit(error); });
    commands.registerBuiltin(QStringLiteral("compose.pin"),
                             [&compose](QString* error) { return compose.pin(error); });
    commands.registerBuiltin(QStringLiteral("compose.cancelAssign"), [&compose](QString*) {
        compose.cancelAssign();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.editPins"),
                             [&compose](QString*) { return compose.editPins(); });
    commands.registerBuiltin(QStringLiteral("compose.browseAudio"),
                             [&compose](QString* error) { return compose.browsePhraseAudio(error); });
    commands.registerBuiltin(QStringLiteral("compose.clearAudio"),
                             [&compose](QString* error) { return compose.clearPhraseAudio(error); });
    commands.registerBuiltin(QStringLiteral("compose.assignAudio"),
                             [&compose](QString* error) { return compose.usePhraseAudio(error); });
    commands.registerBuiltin(QStringLiteral("compose.editShowColors"), [&compose](QString*) {
        compose.showEditColors();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.editShowBorder"), [&compose](QString*) {
        compose.showEditBorder();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.editShowIcons"), [&compose](QString*) {
        compose.showEditIcons();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.iconSearch"), [&compose](QString*) {
        compose.focusIconSearch();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.iconSave"), [&compose](QString*) {
        compose.saveIconPick();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.iconCancel"), [&compose](QString*) {
        compose.cancelIconPick();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("soundboard.newTopic"),
                             [&compose](QString* error) { return compose.newTopic(error); });
    commands.registerBuiltin(QStringLiteral("soundboard.loadStarters"),
                             [&compose](QString* error) { return compose.loadStarters(error); });

    auto bindId = [&](const QString& prefix, bool (ComposeUi::*fn)(const QString&, QString*)) {
        commands.registerPrefix(prefix, [&compose, prefix, fn](const CommandRegistry::Invocation& inv,
                                                               QString* error) {
            return (compose.*fn)(inv.name.mid(prefix.size()), error);
        });
    };
    auto bindVoidId = [&](const QString& prefix, void (ComposeUi::*fn)(const QString&)) {
        commands.registerPrefix(prefix, [&compose, prefix, fn](const CommandRegistry::Invocation& inv,
                                                               QString*) {
            (compose.*fn)(inv.name.mid(prefix.size()));
            return true;
        });
    };
    auto bindInt = [&](const QString& prefix, bool (ComposeUi::*fn)(int, QString*)) {
        commands.registerPrefix(prefix, [&compose, prefix, fn](const CommandRegistry::Invocation& inv,
                                                               QString* error) {
            bool ok = false;
            const int n = inv.name.mid(prefix.size()).toInt(&ok);
            return ok && (compose.*fn)(n, error);
        });
    };
    auto bindVoidInt = [&](const QString& prefix, void (ComposeUi::*fn)(int)) {
        commands.registerPrefix(prefix, [&compose, prefix, fn](const CommandRegistry::Invocation& inv,
                                                               QString*) {
            bool ok = false;
            const int n = inv.name.mid(prefix.size()).toInt(&ok);
            if (!ok) {
                return false;
            }
            (compose.*fn)(n);
            return true;
        });
    };

    bindVoidId(QStringLiteral("compose.applyStyle."), &ComposeUi::applyStyle);
    bindVoidId(QStringLiteral("compose.favStyle."), &ComposeUi::toggleStyleFavorite);
    bindVoidId(QStringLiteral("compose.trashStyle."), &ComposeUi::trashStyle);
    bindVoidId(QStringLiteral("compose.favTag."), &ComposeUi::toggleTagFavorite);
    bindVoidId(QStringLiteral("compose.trashTag."), &ComposeUi::trashTag);
    bindVoidInt(QStringLiteral("compose.stylePage."), &ComposeUi::pageStyles);
    bindVoidInt(QStringLiteral("compose.styleGoto."), &ComposeUi::stylesGoto);
    bindVoidInt(QStringLiteral("compose.tagGoto."), &ComposeUi::tagsGoto);
    bindVoidInt(QStringLiteral("compose.formIndex."), &ComposeUi::nudgeFormIndex);
    bindVoidId(QStringLiteral("compose.pickFormAction."), &ComposeUi::pickFormAction);
    bindVoidInt(QStringLiteral("compose.formCommand."), &ComposeUi::nudgeFormCommand);
    bindVoidInt(QStringLiteral("compose.formCols."), &ComposeUi::nudgeFormCols);
    bindVoidInt(QStringLiteral("compose.formRows."), &ComposeUi::nudgeFormRows);
    commands.registerBuiltin(QStringLiteral("compose.beginStyleName"), [&compose](QString*) {
        compose.beginStyleName();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.beginTagName"), [&compose](QString*) {
        compose.beginTagName();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.toggleBoardActions"), [&compose](QString*) {
        compose.toggleBoardActions();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.openStyles"),
                             [&compose](QString* error) { return compose.openStyles(error); });
    commands.registerBuiltin(QStringLiteral("compose.openTags"),
                             [&compose](QString* error) { return compose.openTags(error); });
    commands.registerBuiltin(QStringLiteral("compose.openFormActions"), [&compose](QString*) {
        compose.openFormActionList();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.closeFormActions"), [&compose](QString*) {
        compose.closeFormActionList();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formPick.voice"), [&compose](QString*) {
        compose.beginFormPick(QStringLiteral("voice"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formPick.style"), [&compose](QString*) {
        compose.beginFormPick(QStringLiteral("style"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formPick.tag"), [&compose](QString*) {
        compose.beginFormPick(QStringLiteral("tag"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formPick.none"), [&compose](QString*) {
        compose.clearFormPick(QStringLiteral("voice"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formClear.voice"), [&compose](QString*) {
        compose.clearFormPick(QStringLiteral("voice"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formClear.style"), [&compose](QString*) {
        compose.clearFormPick(QStringLiteral("style"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formClear.tag"), [&compose](QString*) {
        compose.clearFormPick(QStringLiteral("tag"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("history.clear"),
                             [&compose](QString* error) { return compose.clearHistory(error); });
    commands.registerBuiltin(QStringLiteral("compose.formField.name"), [&compose](QString*) {
        compose.focusFormField(QStringLiteral("name"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.phrase"), [&compose](QString*) {
        compose.focusFormField(QStringLiteral("phrase"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.index"), [&compose](QString*) {
        compose.focusFormField(QStringLiteral("index"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.rows"), [&compose](QString*) {
        compose.focusFormField(QStringLiteral("rows"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.cols"), [&compose](QString*) {
        compose.focusFormField(QStringLiteral("cols"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.save"), [&compose](QString*) {
        compose.saveFormEditor();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.cancel"), [&compose](QString*) {
        compose.cancelFormEditor();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.formField.clear"), [&compose](QString*) {
        compose.clearFormEditor();
        return true;
    });
    bindVoidId(QStringLiteral("compose.insertTag."), &ComposeUi::insertSavedTag);
    bindVoidInt(QStringLiteral("compose.tagPage."), &ComposeUi::pageTags);
    bindId(QStringLiteral("soundboard.edit."), &ComposeUi::openPinEdit);
    bindId(QStringLiteral("soundboard.editTopic."), &ComposeUi::openTopicEdit);
    bindId(QStringLiteral("soundboard.play."), &ComposeUi::playSoundboard);
    bindId(QStringLiteral("soundboard.insert."), &ComposeUi::insertSoundboard);
    bindId(QStringLiteral("soundboard.assign."), &ComposeUi::assignSoundboard);
    bindId(QStringLiteral("soundboard.topic."), &ComposeUi::setTopic);
    bindId(QStringLiteral("history.play."), &ComposeUi::playHistory);
    bindId(QStringLiteral("history.restore."), &ComposeUi::restoreHistory);
    bindId(QStringLiteral("history.delete."), &ComposeUi::deleteHistory);
    bindId(QStringLiteral("history.save."), &ComposeUi::saveHistory);
    bindVoidId(QStringLiteral("speech.voice."), &ComposeUi::selectVoice);
    bindVoidId(QStringLiteral("speech.voicePreview."), &ComposeUi::previewVoice);
    bindVoidId(QStringLiteral("speech.fav.toggle."), &ComposeUi::toggleFavorite);
    bindVoidId(QStringLiteral("speech.lang.set."), &ComposeUi::setLangFilter);
    bindInt(QStringLiteral("compose.iconPick."), &ComposeUi::pickIcon);
    bindVoidInt(QStringLiteral("compose.iconRow."), &ComposeUi::scrollIconRows);
    bindVoidInt(QStringLiteral("compose.pageChips."), &ComposeUi::pageChips);
    bindInt(QStringLiteral("compose.importPick."), &ComposeUi::pickImportFile);
    bindVoidInt(QStringLiteral("compose.importPage."), &ComposeUi::pageImportFiles);
    bindVoidInt(QStringLiteral("compose.fileRow."), &ComposeUi::scrollFileRows);
    bindVoidInt(QStringLiteral("compose.fileCaret."), &ComposeUi::nudgeFileCaret);
    commands.registerBuiltin(QStringLiteral("compose.fileView.list"), [&compose](QString*) {
        compose.setFileTiles(false);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("compose.fileView.tiles"), [&compose](QString*) {
        compose.setFileTiles(true);
        return true;
    });
    bindInt(QStringLiteral("compose.browserGoto."), &ComposeUi::browserGoto);
    bindInt(QStringLiteral("compose.browserPlace."), &ComposeUi::browserPlace);
    bindVoidInt(QStringLiteral("compose.removeWord."), &ComposeUi::removeVisibleWord);
    bindVoidInt(QStringLiteral("compose.acceptPrediction."), &ComposeUi::acceptPrediction);
    bindVoidInt(QStringLiteral("compose.moveEndOfWord."), &ComposeUi::moveEndOfWord);
    bindVoidInt(QStringLiteral("compose.moveStartOfWord."), &ComposeUi::moveStartOfWord);
    bindVoidInt(QStringLiteral("compose.selectWord."), &ComposeUi::selectWord);
    bindVoidInt(QStringLiteral("history.list.goto."), &ComposeUi::historyGoto);
    bindVoidInt(QStringLiteral("speech.voiceList.goto."), &ComposeUi::voicesGoto);

    auto setModel = [&compose](const QString& model) {
        return [&compose, model](QString*) {
            compose.setSpeechModel(model);
            return true;
        };
    };
    commands.registerBuiltin({"speech.model.sapi", "settings.speech.model.sapi"},
                             setModel(QStringLiteral("sapi")));
    commands.registerBuiltin({"speech.model.eleven_v4", "settings.speech.model.eleven_v4"},
                             setModel(QStringLiteral("eleven_v4")));
    commands.registerBuiltin({"speech.model.eleven_v4_turbo",
                              "settings.speech.model.eleven_v4_turbo"},
                             setModel(QStringLiteral("eleven_v4_turbo")));
    // Older boards still name Flash and v3. Both select v4 Turbo.
    commands.registerBuiltin({"speech.model.eleven_flash_v2_5",
                              "settings.speech.model.eleven_flash_v2_5"},
                             setModel(QStringLiteral("eleven_v4_turbo")));
    commands.registerBuiltin({"speech.model.eleven_v3", "settings.speech.model.eleven_v3"},
                             setModel(QStringLiteral("eleven_v4_turbo")));
    commands.registerBuiltin(QStringLiteral("speech.preview"), [&compose](QString*) {
        compose.previewCurrent();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.fav.toggle"), [&compose](QString*) {
        compose.toggleFavorite({});
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.voiceList.next"), [&compose](QString*) {
        compose.voicesPage(1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.voiceList.prev"), [&compose](QString*) {
        compose.voicesPage(-1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.gender.all"), [&compose](QString*) {
        compose.setGenderFilter({});
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.gender.female"), [&compose](QString*) {
        compose.setGenderFilter(QStringLiteral("female"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.gender.male"), [&compose](QString*) {
        compose.setGenderFilter(QStringLiteral("male"));
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.lang.all"), [&compose](QString*) {
        compose.setLangFilter({});
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.lang.browse"), [&compose](QString*) {
        compose.toggleLangBrowse();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.voiceSearch"), [&compose](QString*) {
        compose.toggleVoiceSearch();
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.speed.dec"), [&compose](QString*) {
        compose.nudgeSpeed(-1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.speed.inc"), [&compose](QString*) {
        compose.nudgeSpeed(1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.pitch.dec"), [&compose](QString*) {
        compose.nudgePitch(-1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.pitch.inc"), [&compose](QString*) {
        compose.nudgePitch(1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.volume.dec"), [&compose](QString*) {
        compose.nudgeVolume(-1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("speech.volume.inc"), [&compose](QString*) {
        compose.nudgeVolume(1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("history.list.next"), [&compose](QString*) {
        compose.historyPage(1);
        return true;
    });
    commands.registerBuiltin(QStringLiteral("history.list.prev"), [&compose](QString*) {
        compose.historyPage(-1);
        return true;
    });
}

} // namespace gazer
