card.name = "The Coin"
card.type = "spell"
card.text = "Gain 1 Mana Crystal this turn only. If this is in a hand, cards cannot be attacked."
card.cost = 0

function card.onplay(self, owner)
    owner.mana = owner.mana + 1
end

function card.event(self, owner, event)
    if not self.is_in_hand then
        return
    end

    local attack = event:as_attack()
    if not attack then
        return
    end

    local card_target = attack.target:as_card()
    if card_target then
        print("Attacked a card: " .. card_target.name)
        local _, sim_target, result = attack:simulate()
        print(sim_target:as_card().health)
        print(result)

        event:cancel()
        attack.attacker:closest_player():send_message("The Coin is blocking this attack.", "error")
    end

    local player_target = attack.target:as_player()
    if player_target then
        print("Attacked a player: " .. player_target.username)
    end
end
