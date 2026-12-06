card.name = "The Coin"
card.type = "spell"
card.text = "Gain 1 Mana Crystal this turn only. If this is in a hand, cards cannot be attacked."
card.cost = 0

function card.onplay(self, owner)
    owner.mana = owner.mana + 1
end

function card.event(self, owner, event)
    -- if self.location ~= "hand" then
    --     return
    -- end

    local attack = event:as_attack()
    if not attack then
        return
    end

    local card_target = attack.target:as_card()
    if card_target then
        print("Attacked a card: " .. card_target.name)
        event:cancel()
    end

    local player_target = attack.target:as_player()
    if player_target then
        print("Attacked a player: " .. player_target.username)
    end
end
