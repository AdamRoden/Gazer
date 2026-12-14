#pragma once

#include <QByteArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>
#include <cstdint>

namespace gazer {

class SpeechHistory;

struct SoundboardButton {
    QString id;
    QString label;
    QString icon;
    QString color;
    /// Custom border. When set, the label uses this color too.
    QString borderColor;
    QString sourceText;
    QString utteranceText;
    QString clipId;
    /// Empty until normalize or an explicit save. `speak`, `playSound`, `assign`, or `command`.
    QString actionType;
    QString actionVoiceId;
    QString actionStyle;
    QString actionTag;
    QString actionCommand;
    bool effectsBaked = false;
    int col = 0;
    int row = 0;
    int colSpan = 1;
    int rowSpan = 1;
};

struct SoundboardTopic {
    QString id;
    QString name;
    QString icon;
    QString color;
    /// Custom border. When set, the label uses this color too.
    QString borderColor;
    int gridCols = 4;
    int gridRows = 3;
    QVector<SoundboardButton> buttons;
};

/// JSON soundboard + on-disk MPEG clips. No UI.
class SoundboardStore {
public:
    /// Same board limits as Gazer Web (12 columns, 8 rows).
    static constexpr int kMaxCols = 12;
    static constexpr int kMaxRows = 8;
    static constexpr qint64 kMaxTotalBytes = 200ll * 1024 * 1024;
    static constexpr qint64 kMaxClipBytes = 5ll * 1024 * 1024;
    /// Voice `aac-workspace` JSON. Larger exports drop audio and keep phrases.
    static constexpr qint64 kWorkspaceMaxBytes = 20ll * 1024 * 1024;

    struct WorkspaceExportSettings {
        QString model;
        double speed = 1.0;
        double pitch = 1.0;
        int volumeStop = 1;
        QString theme;
        QString accentColor;
        /// 0 means the file did not set a font size. Otherwise 16–48.
        int fontSize = 0;
    };

    struct WorkspaceImportedSettings {
        bool hasModel = false;
        QString model;
        bool hasSpeed = false;
        double speed = 1.0;
        bool hasPitch = false;
        double pitch = 1.0;
        bool hasVolume = false;
        double volume = 1.0;
        bool hasTheme = false;
        QString theme;
        bool hasAccent = false;
        QString accentColor;
        bool hasFontSize = false;
        int fontSize = 28;
    };

    enum class WorkspaceMode { Replace, Merge };

    explicit SoundboardStore(QString rootDir = {});

    [[nodiscard]] QString rootDir() const { return m_root; }
    [[nodiscard]] QString boardsPath() const;
    [[nodiscard]] QString clipsDir() const;

    bool load(QString* error = nullptr);
    bool save(QString* error = nullptr) const;

    [[nodiscard]] const QVector<SoundboardTopic>& topics() const { return m_topics; }
    [[nodiscard]] QString activeTopicId() const { return m_activeTopicId; }
    [[nodiscard]] SoundboardTopic* activeTopic();
    [[nodiscard]] const SoundboardTopic* activeTopic() const;

    bool setActiveTopic(const QString& id);
    bool newTopic(QString* error = nullptr);
    bool removeTopic(const QString& id, QString* error = nullptr);
    bool setTopicColor(const QString& id, const QString& color, QString* error = nullptr);
    bool setTopicBorder(const QString& id, const QString& color, QString* error = nullptr);
    bool setTopicIcon(const QString& id, const QString& icon, QString* error = nullptr);
    bool renameTopic(const QString& id, const QString& name, QString* error = nullptr);

    [[nodiscard]] SoundboardTopic* findTopic(const QString& id);
    [[nodiscard]] const SoundboardTopic* findTopic(const QString& id) const;
    /// Fill the active topic with everyday starters if it has no buttons.
    bool loadStarters(QString* error = nullptr);

    [[nodiscard]] SoundboardButton* buttonAt(SoundboardTopic& topic, int row, int col);
    [[nodiscard]] const SoundboardButton* buttonAt(const SoundboardTopic& topic, int row,
                                                   int col) const;
    [[nodiscard]] SoundboardButton* findButton(const QString& buttonId);
    [[nodiscard]] const SoundboardButton* findButton(const QString& buttonId) const;

    /// Create or overwrite the button at `row,col` on the active topic.
    bool assignCell(int row, int col, const SoundboardButton& seed, QString* error = nullptr);
    bool removeButton(const QString& buttonId, QString* error = nullptr);
    bool setButtonColor(const QString& buttonId, const QString& color, QString* error = nullptr);
    bool setButtonBorder(const QString& buttonId, const QString& color, QString* error = nullptr);
    bool setButtonIcon(const QString& buttonId, const QString& icon, QString* error = nullptr);
    bool setButtonLabel(const QString& buttonId, const QString& label, QString* error = nullptr);
    /// Spoken text for a phrase button. Empty clears it and leaves a clip alone.
    bool setButtonUtterance(const QString& buttonId, const QString& text, QString* error = nullptr);
    /// Replace the saved audio. Clears spoken text. Does not change the action type.
    bool setButtonClip(const QString& buttonId, const QString& clipId, QString* error = nullptr);
    /// Store the button action. Does not infer a type from the phrase or clip.
    bool setButtonAction(const QString& buttonId, const SoundboardButton& action,
                         QString* error = nullptr);
    /// Column count. Phrases stay in their cells. Fails when one would sit outside.
    bool setTopicGridCols(const QString& id, int cols, QString* error = nullptr);
    /// Row count. Phrases stay in their cells. Fails when one would sit outside.
    bool setTopicGridRows(const QString& id, int rows, QString* error = nullptr);
    /// Row and column count together. Phrases stay in their cells.
    bool setTopicGridSize(const QString& id, int cols, int rows, QString* error = nullptr);
    /// Move a topic by `delta` places in the sidebar order.
    bool moveTopic(const QString& id, int delta, QString* error = nullptr);
    /// Move a button by `delta` places in row-major order, then pack the grid.
    bool moveButton(const QString& buttonId, int delta, QString* error = nullptr);
    /// Put a button on cell `slot` (row-major). Grows the grid so the last cell is reachable.
    bool placeButtonAt(const QString& buttonId, int slot, QString* error = nullptr);

    [[nodiscard]] QString clipPath(const QString& clipId) const;
    [[nodiscard]] static bool validClipId(const QString& clipId);
    /// `wav`, `mp3`, `m4a`, `aac`, `wma`, `ogg`, or `flac`. Empty when `suffix` is not audio.
    [[nodiscard]] static QString storedAudioSuffix(const QString& suffix);
    [[nodiscard]] static QStringList audioNameFilters();

    /// Copy `srcPath` into clips/. Returns the new clip id.
    /// Evicts oldest history (via `history`) then unreferenced clips before refusing at cap.
    QString importClip(const QString& srcPath, QString* error = nullptr,
                       SpeechHistory* history = nullptr);
    void evictUnreferencedClips();
    void setMaxTotalBytes(qint64 n);

    static QVector<SoundboardTopic> starterTopics();
    static void clampTopic(SoundboardTopic* topic);
    static void repackSequential(SoundboardTopic* topic);

    /// Voice-compatible `aac-workspace` v1. Rejects `gazer-soundboard`.
    /// Does not write `boards.json`. `load` / `save` stay on gazer-soundboard.
    /// `onlyTopicId` writes that one topic. Empty writes every topic.
    [[nodiscard]] QByteArray exportWorkspace(const WorkspaceExportSettings& settings,
                                             bool* audioOmitted = nullptr,
                                             qint64 maxBytes = kWorkspaceMaxBytes,
                                             const QString& onlyTopicId = {}) const;
    bool importWorkspace(const QJsonObject& root, WorkspaceMode mode,
                         WorkspaceImportedSettings* imported = nullptr,
                         QString* error = nullptr);
    /// Put topics back after a failed save, then evict clips the import added.
    void restoreTopics(QVector<SoundboardTopic> topics, const QString& activeId);

private:
    void normalizeAll();
    [[nodiscard]] QStringList referencedClipIds() const;
    [[nodiscard]] qint64 usedBytes() const;
    static QString makeId();

    QString m_root;
    QString m_activeTopicId;
    QVector<SoundboardTopic> m_topics;
    qint64 m_maxBytes = kMaxTotalBytes;
};

} // namespace gazer
